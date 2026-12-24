use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
};

static NEXT_ID: AtomicUsize = AtomicUsize::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new(extension: &str, source: &str) -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("aflyx-cli-{}-{id}.{extension}", std::process::id()));
        fs::write(&path, source).expect("fixture must be written");
        Self(path)
    }

    fn path(&self) -> &std::path::Path {
        &self.0
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_aflyx"))
        .args(args)
        .output()
        .expect("Aflyx CLI must start")
}

#[test]
fn help_is_successful_and_documents_source_extension() {
    let output = run(&["--help"]);
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("aflyx check <archivo.aflyx>"));
    assert!(stdout.contains(".aflyx"));
}

#[test]
fn version_is_successful() {
    let output = run(&["--version"]);
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains(env!("CARGO_PKG_VERSION")));
}

#[test]
fn check_accepts_valid_aflyx_source_without_dumping_ast() {
    let fixture = Fixture::new(
        "aflyx",
        "funcion doble(x: Entero64) -> Entero64:\n    retornar x * 2\n\nprincipal:\n    let total: Entero64 = doble(21)\n",
    );
    let path = fixture.path().to_str().expect("UTF-8 temp path");
    let output = run(&["check", path]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).trim(),
        "Aflyx: sintaxis, semántica, efectos, HIR y CFG válidos"
    );
}

#[test]
fn check_rejects_semantic_errors_with_nonzero_exit() {
    let fixture = Fixture::new("aflyx", "principal:\n    let total = nombre_inexistente\n");
    let path = fixture.path().to_str().expect("UTF-8 temp path");
    let output = run(&["check", path]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Nombre no definido"));
    assert!(stderr.contains("error[2:"));
}

#[test]
fn check_rejects_missing_transitive_effect_declaration() {
    let fixture = Fixture::new(
        "aflyx",
        "funcion leer() -> Entero64 necesita Fs:\n    retornar 1\n\nfuncion iniciar() -> Entero64:\n    retornar leer()\n\nprincipal:\n    let valor = iniciar()\n",
    );
    let path = fixture.path().to_str().expect("UTF-8 temp path");
    let output = run(&["check", path]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("falta la capacidad 'Fs'"), "{stderr}");
}

#[test]
fn check_rejects_read_before_definite_initialization() {
    let fixture = Fixture::new(
        "aflyx",
        "principal:\n    var valor: Entero64\n    let copia = valor\n",
    );
    let path = fixture.path().to_str().expect("UTF-8 temp path");
    let output = run(&["check", path]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("se utiliza antes de estar inicializada"),
        "{stderr}"
    );
}

#[test]
fn cli_rejects_wrong_source_extension() {
    let fixture = Fixture::new("txt", "principal:\n");
    let path = fixture.path().to_str().expect("UTF-8 temp path");
    let output = run(&["check", path]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("se requiere .aflyx"));
}

#[test]
fn cli_reports_missing_source_file() {
    let path = std::env::temp_dir().join(format!("aflyx-cli-missing-{}.aflyx", std::process::id()));
    let output = run(&["check", path.to_str().expect("UTF-8 temp path")]);
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("No se pudo leer"));
}

#[test]
fn cli_rejects_unknown_command_and_missing_arguments() {
    let unknown = run(&["compile", "examples/hello.aflyx"]);
    assert_eq!(unknown.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&unknown.stderr).contains("Comando desconocido"));

    let missing = run(&["check"]);
    assert_eq!(missing.status.code(), Some(2));
}
