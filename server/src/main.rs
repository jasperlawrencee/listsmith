//! Self-hosted Listsmith: serves the UI to browsers and runs the same commands
//! as the desktop app (`listsmith::app`) over HTTP.
//!
//! `POST /api/<command>` takes the command's arguments as a JSON object and
//! answers with the result as JSON (200), or the error message as a JSON string (400).

use std::io::Read;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use tiny_http::{Header, Method, Request, Response, Server};

use listsmith::{CardData, DeckLibrary, app};

const USAGE: &str = "\
Usage: listsmith-server [--host ADDR] [--port PORT] [--data DIR]

  --host ADDR  Address to listen on (default 127.0.0.1: this machine only).
               Use 0.0.0.0 to let other devices on your network connect.
               There is no login, so only do that on networks you trust.
  --port PORT  Port to listen on (default 8080).
  --data DIR   Where saved decks and downloaded card data go. Default: your user's
               app-data folder, e.g. ~/.local/share/listsmith-server on Linux,
               ~/Library/Application Support/listsmith-server on macOS,
               %APPDATA%\\listsmith-server on Windows.";

/// Largest request body accepted; decklists are a few KB.
const MAX_BODY: u64 = 1024 * 1024;

struct State {
    library: DeckLibrary,
    card_data: CardData,
    /// Latest progress of a running card data update, for the UI to poll.
    progress: Mutex<Value>,
}

fn main() {
    let mut host = "127.0.0.1".to_string();
    let mut port = "8080".to_string();
    let mut data = default_data_dir();
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        let target = match flag.as_str() {
            "--host" => &mut host,
            "--port" => &mut port,
            "--data" => {
                data = args.next().map(PathBuf::from).unwrap_or_else(|| exit_usage());
                continue;
            }
            _ => exit_usage(),
        };
        *target = args.next().unwrap_or_else(|| exit_usage());
    }

    let library = DeckLibrary::open(data.join("decks")).unwrap_or_else(|e| {
        eprintln!("Can't open the deck folder in {}: {e}", data.display());
        std::process::exit(1);
    });
    let state = Arc::new(State {
        library,
        card_data: CardData::load(data.join("card-data").join("cards.json")),
        progress: Mutex::new(Value::Null),
    });

    let addr = format!("{host}:{port}");
    let server = Server::http(&addr).unwrap_or_else(|e| {
        eprintln!("Can't listen on {addr}: {e}");
        std::process::exit(1);
    });
    println!("Listsmith is running at http://{addr}  (data in {})", data.display());
    if host != "127.0.0.1" && host != "localhost" {
        println!("Anyone who can reach this address can use it: there is no login.");
    }

    for request in server.incoming_requests() {
        let state = state.clone();
        // One thread per request, so a long card data update doesn't block the UI.
        std::thread::spawn(move || handle(request, &state));
    }
}

/// The OS's per-user data folder, so the library doesn't depend on where the
/// server was started. Falls back to ./listsmith-data if the OS doesn't say.
fn default_data_dir() -> PathBuf {
    let env = |key: &str| std::env::var_os(key).filter(|v| !v.is_empty()).map(PathBuf::from);
    let base = if cfg!(windows) {
        env("APPDATA")
    } else if cfg!(target_os = "macos") {
        env("HOME").map(|home| home.join("Library/Application Support"))
    } else {
        env("XDG_DATA_HOME").or_else(|| env("HOME").map(|home| home.join(".local/share")))
    };
    base.map_or_else(|| PathBuf::from("listsmith-data"), |dir| dir.join("listsmith-server"))
}

fn exit_usage() -> ! {
    eprintln!("{USAGE}");
    std::process::exit(2);
}

fn handle(mut request: Request, state: &State) {
    let path = request.url().split('?').next().unwrap_or("").to_string();
    let response = match (request.method(), path.as_str()) {
        (Method::Get, "/" | "/index.html") => file(include_str!("../../ui/index.html"), "text/html"),
        (Method::Get, "/app.js") => file(include_str!("../../ui/app.js"), "text/javascript"),
        (Method::Get, "/styles.css") => file(include_str!("../../ui/styles.css"), "text/css"),
        (Method::Post, p) if p.starts_with("/api/") => {
            let result = read_args(&mut request).and_then(|args| run(&p[5..], args, state));
            match result {
                Ok(value) => json(&value, 200),
                Err(err) => json(&err, 400),
            }
        }
        _ => Response::from_string("Not found").with_status_code(404),
    };
    let _ = request.respond(response);
}

fn file(body: &'static str, kind: &str) -> Response<std::io::Cursor<Vec<u8>>> {
    Response::from_string(body).with_header(content_type(&format!("{kind}; charset=utf-8")))
}

fn json(value: &impl Serialize, status: u16) -> Response<std::io::Cursor<Vec<u8>>> {
    Response::from_string(serde_json::to_string(value).unwrap_or_else(|_| "null".into()))
        .with_status_code(status)
        .with_header(content_type("application/json"))
}

fn content_type(value: &str) -> Header {
    Header::from_bytes("Content-Type", value).expect("valid header")
}

fn read_args(request: &mut Request) -> Result<Value, String> {
    let mut body = String::new();
    request
        .as_reader()
        .take(MAX_BODY + 1)
        .read_to_string(&mut body)
        .map_err(|e| format!("Couldn't read the request: {e}"))?;
    if body.len() as u64 > MAX_BODY {
        return Err("Request is too large.".into());
    }
    if body.trim().is_empty() {
        return Ok(Value::Object(Default::default()));
    }
    let args: Value = serde_json::from_str(&body).map_err(|e| format!("Bad request: {e}"))?;
    if !args.is_object() {
        return Err("Bad request: arguments must be a JSON object.".into());
    }
    Ok(args)
}

/// Takes the argument `key` out of `args` (a missing key reads as `null`).
fn arg<T: DeserializeOwned>(args: &mut Value, key: &str) -> Result<T, String> {
    serde_json::from_value(args[key].take()).map_err(|e| format!("Bad argument \"{key}\": {e}"))
}

fn to_json(value: impl Serialize) -> Result<Value, String> {
    serde_json::to_value(value).map_err(|e| e.to_string())
}

/// Runs one UI command. Names and arguments match the Tauri commands.
fn run(command: &str, mut a: Value, s: &State) -> Result<Value, String> {
    let a = &mut a;
    let (library, card_data) = (&s.library, &s.card_data);
    match command {
        "analyze_deck" => {
            let (text, name): (String, String) = (arg(a, "text")?, arg(a, "name")?);
            to_json(app::analyze_deck(&text, &name, arg(a, "game")?, arg(a, "format")?, card_data))
        }
        "compare_decks" => to_json(app::compare_decks(&arg(a, "base")?, &arg(a, "variant")?, arg(a, "mode")?)),
        "export_deck" => to_json(app::export_deck(&arg(a, "deck")?, card_data)),
        "list_decks" => to_json(app::list_decks(library)?),
        "save_deck" => to_json(app::save_deck(&arg(a, "deck")?, library)?),
        "load_deck" => to_json(app::load_deck(&arg::<String>(a, "name")?, library, card_data)?),
        "delete_deck" => to_json(app::delete_deck(&arg::<String>(a, "name")?, library)?),
        "library_dir" => to_json(app::library_dir(library)),
        "rules_info" => to_json(app::rules_info(arg(a, "game")?, arg(a, "format")?, card_data)),
        "card_prints" => to_json(app::card_prints(&arg(a, "card")?, card_data)),
        "update_card_data" => {
            *s.progress.lock().unwrap() = Value::Null;
            to_json(app::update_card_data(card_data, &|p| {
                *s.progress.lock().unwrap() = serde_json::to_value(&p).unwrap_or(Value::Null);
            })?)
        }
        "update_progress" => Ok(s.progress.lock().unwrap().clone()),
        "reset_card_data" => to_json(app::reset_card_data(card_data)?),
        "app_version" => to_json(env!("CARGO_PKG_VERSION")),
        _ => Err(format!("Unknown command \"{command}\".")),
    }
}
