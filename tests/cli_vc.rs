use std::{fs, process::Command};

fn generate(source: &str, label: &str) -> std::process::Output {
    let path =
        std::env::temp_dir().join(format!("aflyx-vc-{}-{label}.aflyx", std::process::id()));
    fs::write(&path, source).expect("temporary Aflyx source must be written");
    let output = Command::new(env!("CARGO_BIN_EXE_aflyx"))
        .arg("vc")
        .arg(&path)
        .output()
        .expect("Aflyx CLI must execute");
    let _ = fs::remove_file(path);
    output
}

#[test]
fn vc_cli_prints_generated_formula_without_claiming_proof() {
    let output = generate(
        concat!(
            "funcion identidad(x: Entero64) -> Entero64:\n",
            "    garantiza resultado == x\n",
            "    retornar x\n",
        ),
        "identity",
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(0));
    assert!(stdout.contains("VC GENERATED (not proven)"));
    assert!(stdout.contains("arg0"));
    assert!(stdout.contains("Generación completa; ninguna obligación ha sido demostrada."));
}

#[test]
fn vc_cli_reports_when_no_postconditions_exist() {
    let output = generate(
        concat!(
            "funcion identidad(x: Entero64) -> Entero64:\n",
            "    retornar x\n",
        ),
        "no-contract",
    );
    assert_eq!(output.status.code(), Some(0));
    assert!(
        String::from_utf8_lossy(&output.stdout)
            .contains("No hay postcondiciones que generen VCs.")
    );
}
