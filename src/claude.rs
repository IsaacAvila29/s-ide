//! Claude Code como motor de IA: se lanza el CLI `claude` instalado en la máquina en modo
//! no interactivo, así que usa la sesión con la que el usuario ya inició (su suscripción).
//! El editor nunca lee ni guarda credenciales.

use std::{
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
};

use anyhow::{Context as _, Result, bail};

#[derive(Debug, PartialEq)]
pub enum Event {
    /// Un trozo más de la respuesta.
    Delta(String),
    /// Respuesta completa, o el motivo del fallo.
    Finished(std::result::Result<String, String>),
}

/// Una petición en curso. Al soltarla se mata el proceso (cancelar).
pub struct Request {
    pub events: async_channel::Receiver<Event>,
    child: Arc<Mutex<Option<Child>>>,
}

impl Drop for Request {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.lock().ok().and_then(|mut slot| slot.take()) {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// Ubica un ejecutable. Una app lanzada desde el Finder no hereda el PATH de la terminal,
/// así que también se miran las rutas de instalación habituales. Con `override_var`, esa
/// variable de entorno manda si está definida.
pub fn find_binary(name: &str, override_var: Option<&str>) -> Option<PathBuf> {
    if let Some(path) = override_var.and_then(std::env::var_os).map(PathBuf::from) {
        return path.is_file().then_some(path);
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let mut candidates: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|path| std::env::split_paths(&path).map(|dir| dir.join(name)).collect())
        .unwrap_or_default();
    if let Some(home) = home {
        candidates.push(home.join(".local/bin").join(name));
        candidates.push(home.join(".claude/local").join(name));
    }
    candidates.push(Path::new("/opt/homebrew/bin").join(name));
    candidates.push(Path::new("/usr/local/bin").join(name));
    candidates.into_iter().find(|path| path.is_file())
}

pub fn binary() -> Option<PathBuf> {
    find_binary("claude", Some("SIDE_CLAUDE_BIN"))
}

/// Pide a Claude una respuesta de solo texto (sin herramientas: no puede tocar archivos
/// ni ejecutar nada) y la entrega por trozos.
pub fn ask(cwd: &Path, system: &str, prompt: String, model: &str) -> Result<Request> {
    let binary = binary().context(
        "No encuentro Claude Code. Instálalo o indica su ruta en SIDE_CLAUDE_BIN",
    )?;
    ask_with(&binary, cwd, system, prompt, model)
}

fn ask_with(
    binary: &Path,
    cwd: &Path,
    system: &str,
    prompt: String,
    model: &str,
) -> Result<Request> {
    let mut child = Command::new(binary)
        .current_dir(cwd)
        .args(["-p", "--output-format", "stream-json", "--verbose", "--include-partial-messages"])
        // Solo texto: ninguna herramienta, ningún servidor MCP, ningún comando.
        .args(["--tools", "", "--strict-mcp-config", "--disable-slash-commands"])
        // Sin los ajustes de usuario: sus hooks y plugins están pensados para sesiones
        // interactivas y aquí solo añadirían espera e instrucciones ajenas.
        .args(["--setting-sources", "project", "--no-session-persistence"])
        .args(["--model", model, "--system-prompt", system])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("no se pudo ejecutar {}", binary.display()))?;

    let (Some(mut stdin), Some(stdout), Some(mut stderr)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        bail!("no se pudo conectar con Claude Code");
    };
    let child = Arc::new(Mutex::new(Some(child)));
    let (tx, rx) = async_channel::unbounded();

    std::thread::spawn(move || {
        // El prompt va por la entrada estándar; al cerrarla, Claude empieza.
        let _ = stdin.write_all(prompt.as_bytes());
        drop(stdin);

        let mut streamed = String::new();
        let mut outcome = None;
        for line in BufReader::new(stdout).lines().map_while(|line| line.ok()) {
            match parse_line(&line) {
                Some(Parsed::Delta(text)) => {
                    streamed.push_str(&text);
                    if tx.send_blocking(Event::Delta(text)).is_err() {
                        return; // Nadie escucha: se canceló.
                    }
                }
                Some(Parsed::Result { ok: true, text }) => {
                    outcome = Some(Ok(if text.is_empty() { streamed.clone() } else { text }));
                }
                Some(Parsed::Result { ok: false, text }) => outcome = Some(Err(text)),
                None => {}
            }
        }
        let outcome = outcome.unwrap_or_else(|| {
            let mut errors = String::new();
            let _ = stderr.read_to_string(&mut errors);
            match errors.trim() {
                "" if !streamed.is_empty() => Ok(streamed),
                "" => Err("Claude Code terminó sin responder".to_string()),
                errors => Err(errors.to_string()),
            }
        });
        let _ = tx.send_blocking(Event::Finished(outcome));
    });

    Ok(Request { events: rx, child })
}

#[derive(Debug, PartialEq)]
enum Parsed {
    Delta(String),
    Result { ok: bool, text: String },
}

/// Interpreta una línea de `--output-format stream-json`.
fn parse_line(line: &str) -> Option<Parsed> {
    let value: serde_json::Value = serde_json::from_str(line).ok()?;
    match value["type"].as_str()? {
        "stream_event" => {
            let event = &value["event"];
            let is_text = event["type"] == "content_block_delta"
                && event["delta"]["type"] == "text_delta";
            is_text.then(|| Parsed::Delta(event["delta"]["text"].as_str().unwrap_or("").into()))
        }
        "result" => Some(Parsed::Result {
            ok: !value["is_error"].as_bool().unwrap_or(false),
            text: value["result"].as_str().unwrap_or("").to_string(),
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_stream_json_lines() {
        let delta = r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"ho\nla"}}}"#;
        assert_eq!(parse_line(delta), Some(Parsed::Delta("ho\nla".into())));

        let thinking = r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"thinking_delta","thinking":"mmm"}}}"#;
        assert_eq!(parse_line(thinking), None);
        assert_eq!(parse_line(r#"{"type":"system","subtype":"init"}"#), None);
        assert_eq!(parse_line("no es json"), None);

        let ok = r#"{"type":"result","subtype":"success","is_error":false,"result":"hola"}"#;
        assert_eq!(parse_line(ok), Some(Parsed::Result { ok: true, text: "hola".into() }));
        let failed = r#"{"type":"result","subtype":"error","is_error":true,"result":"Please run /login"}"#;
        assert_eq!(
            parse_line(failed),
            Some(Parsed::Result { ok: false, text: "Please run /login".into() })
        );
    }

    /// Un `claude` de mentira: comprueba el proceso entero sin gastar uso real.
    fn fake_claude(name: &str, script: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = std::env::temp_dir()
            .join(format!("s-ide-test-{}-claude-{name}", std::process::id()));
        std::fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn collect(request: &Request) -> Vec<Event> {
        let mut events = Vec::new();
        while let Ok(event) = request.events.recv_blocking() {
            events.push(event);
        }
        events
    }

    #[test]
    fn streams_deltas_then_the_final_result() {
        // El script devuelve como resultado lo que recibió por la entrada estándar.
        let binary = fake_claude(
            "ok",
            r#"prompt=$(cat)
echo '{"type":"system","subtype":"init"}'
echo '{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"uno "}}}'
echo '{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"dos"}}}'
echo "{\"type\":\"result\",\"is_error\":false,\"result\":\"$prompt\"}""#,
        );
        let request =
            ask_with(&binary, &std::env::temp_dir(), "sistema", "eco".to_string(), "m").unwrap();
        assert_eq!(
            collect(&request),
            [
                Event::Delta("uno ".into()),
                Event::Delta("dos".into()),
                Event::Finished(Ok("eco".into())),
            ]
        );
        std::fs::remove_file(binary).unwrap();
    }

    #[test]
    fn reports_failures_from_result_and_from_stderr() {
        let binary = fake_claude(
            "login",
            r#"cat > /dev/null
echo '{"type":"result","is_error":true,"result":"Please run /login"}'"#,
        );
        let request = ask_with(&binary, &std::env::temp_dir(), "", String::new(), "m").unwrap();
        assert_eq!(collect(&request), [Event::Finished(Err("Please run /login".into()))]);
        std::fs::remove_file(binary).unwrap();

        let binary = fake_claude("crash", "cat > /dev/null\necho 'se rompió' >&2\nexit 1");
        let request = ask_with(&binary, &std::env::temp_dir(), "", String::new(), "m").unwrap();
        assert_eq!(collect(&request), [Event::Finished(Err("se rompió".into()))]);
        std::fs::remove_file(binary).unwrap();
    }
}
