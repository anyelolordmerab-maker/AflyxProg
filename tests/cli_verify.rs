use std::{fs, process::Command};

fn verify(source: &str, label: &str) -> std::process::Output {
    let path =
        std::env::temp_dir().join(format!("aflyx-verify-{}-{label}.aflyx", std::process::id()));
    fs::write(&path, source).expect("temporary Aflyx source must be written");
    let output = Command::new(env!("CARGO_BIN_EXE_aflyx"))
        .arg("verify")
        .arg(&path)
        .output()
        .expect("Aflyx CLI must execute");
    let _ = fs::remove_file(path);
    output
}

#[test]
fn verify_cli_returns_success_for_proven_contracts() {
    let output = verify(
        concat!(
            "funcion identidad(x: Entero64) -> Entero64:\n",
            "    garantiza resultado == x\n",
            "    retornar x\n",
            "principal:\n",
            "    let salida = identidad(5)\n",
        ),
        "proven",
    );
    assert_eq!(output.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&output.stdout).contains("PROVEN"));
}

#[test]
fn verify_cli_returns_failure_for_refuted_contracts() {
    let output = verify(
        concat!(
            "funcion identidad(x: Entero64) -> Entero64:\n",
            "    garantiza resultado > x\n",
            "    retornar x\n",
        ),
        "refuted",
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stdout).contains("REFUTED"));
}

#[test]
fn verify_cli_does_not_treat_unknown_as_success() {
    let output = verify(
        concat!(
            "funcion incrementar(x: Entero64) -> Entero64:\n",
            "    garantiza resultado > x\n",
            "    retornar x * 2\n",
        ),
        "unknown",
    );
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stdout).contains("UNKNOWN"));
}

#[test]
fn verify_cli_uses_propositional_mir_vcs_for_multiple_return_paths() {
    let output = verify(
        concat!(
            "funcion conserva(x: Booleano) -> Booleano:\n",
            "    garantiza resultado == x\n",
            "    si x:\n",
            "        retornar x\n",
            "    sino:\n",
            "        retornar x\n",
        ),
        "branch-vc",
    );
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("PROVEN"));
    assert!(stdout.contains("tautologías de la abstracción proposicional conservadora"));
}
