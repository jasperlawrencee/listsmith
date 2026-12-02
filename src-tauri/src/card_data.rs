//! The card data the app checks decks against: the data built into the app,
//! or a newer copy downloaded with "Check for new cards".

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};

use deck_reveal::CardDatabase;
use deck_reveal::carddb::BUNDLED_JSON;

pub struct CardData {
    current: RwLock<Current>,
    /// Where downloaded data is kept, e.g. %APPDATA%\com.deckreveal.desktop\card-data\cards.json.
    file: PathBuf,
    updating: AtomicBool,
}

struct Current {
    db: Arc<CardDatabase>,
    downloaded: bool,
}

impl CardData {
    /// Uses the downloaded data if it's valid and at least as new as the built-in data.
    pub fn load(file: PathBuf) -> Self {
        let bundled = Arc::new(CardDatabase::from_json(BUNDLED_JSON).expect("built-in card data is valid"));
        let downloaded = fs::read_to_string(&file)
            .ok()
            .and_then(|json| CardDatabase::from_json(&json).ok())
            // Dates are YYYY-MM-DD, so string order is date order.
            .filter(|db| db.generated >= bundled.generated);

        let current = match downloaded {
            Some(db) => Current { db: Arc::new(db), downloaded: true },
            None => Current { db: bundled, downloaded: false },
        };
        Self { current: RwLock::new(current), file, updating: AtomicBool::new(false) }
    }

    pub fn db(&self) -> Arc<CardDatabase> {
        self.current.read().unwrap().db.clone()
    }

    pub fn is_downloaded(&self) -> bool {
        self.current.read().unwrap().downloaded
    }

    pub fn is_updating(&self) -> bool {
        self.updating.load(Ordering::SeqCst)
    }

    /// Marks an update as running. Returns `None` if one already is.
    pub fn begin_update(&self) -> Option<UpdateGuard<'_>> {
        self.updating
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .ok()
            .map(|_| UpdateGuard(&self.updating))
    }

    /// Saves newly downloaded data and switches to it.
    pub fn install(&self, db: CardDatabase) -> Result<(), String> {
        if let Some(dir) = self.file.parent() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        // Write then rename, so a crash can't leave a half-written file.
        let tmp = self.file.with_extension("json.tmp");
        fs::write(&tmp, db.to_json()).map_err(|e| e.to_string())?;
        fs::rename(&tmp, &self.file).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            e.to_string()
        })?;
        *self.current.write().unwrap() = Current { db: Arc::new(db), downloaded: true };
        Ok(())
    }

    /// Deletes downloaded data and goes back to the built-in data.
    pub fn reset(&self) -> Result<(), String> {
        match fs::remove_file(&self.file) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.to_string()),
        }
        let bundled = CardDatabase::from_json(BUNDLED_JSON).expect("built-in card data is valid");
        *self.current.write().unwrap() = Current { db: Arc::new(bundled), downloaded: false };
        Ok(())
    }
}

/// Clears the "updating" flag when dropped, however the update ends.
pub struct UpdateGuard<'a>(&'a AtomicBool);

impl Drop for UpdateGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}
