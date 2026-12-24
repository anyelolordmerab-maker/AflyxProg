use std::{env, fs, path::Path, process};

use aflyx::{
    Diagnostic, cfg::build_program, dataflow::check_definite_initialization, effects,
    hir::lower_program, parser::parse_expression, program::parse_program, semantic::analyze,
    symbols::resolve,
};

const USAGE: &str = "Aflyx compiler

Uso:
  aflyx --help
  aflyx --version
  aflyx expr <archivo.aflyx>
  aflyx check <archivo.aflyx>

Comandos:
  expr   Analiza una expresión e imprime su AST.
  check  Valida sintaxis y semántica del programa.

Los archivos fuente deben utilizar la extensión .aflyx.";

fn print_diagnostics(source: &str, diagnostics: &[Diagnostic]) {
    for diagnostic in diagnostics {
        let offset = diagnostic.span.start.min(source.len());
        let safe_offset = (0..=offset)
            .rev()
            .find(|candidate| source.is_char_boundary(*candidate))
            .unwrap_or(0);
        let prefix = &source[..safe_offset];
        let line = prefix.bytes().filter(|b| *b == b'\n').count() + 1;
        let column = prefix.rsplit('\n').next().unwrap_or("").chars().count() + 1;

        eprintln!(
            "error[{line}:{column}]: {} (bytes {}..{})",
            diagnostic.message, diagnostic.span.start, diagnostic.span.end
        );
    }
}

fn usage() {
    println!("{USAGE}");
}

fn fail(message: impl std::fmt::Display, code: i32) -> ! {
    eprintln!("{message}");
    process::exit(code);
}

fn main() {
    let args: Vec<String> = env::args().collect();

    if args.len() == 2 && matches!(args[1].as_str(), "--version" | "-V") {
        println!("Aflyx compiler {}", env!("CARGO_PKG_VERSION"));
        return;
    }

    if args.len() == 2 && matches!(args[1].as_str(), "--help" | "-h") {
        usage();
        return;
    }

    if args.len() != 3 {
        usage();
        process::exit(2);
    }

    let command = args[1].as_str();
    if !matches!(command, "expr" | "check") {
        usage();
        fail(format!("Comando desconocido: '{command}'"), 2);
    }

    let path = Path::new(&args[2]);
    if path
        .extension()
        .is_none_or(|extension| extension != "aflyx")
    {
        fail(
            format!(
                "Extensión no válida para '{}': se requiere .aflyx",
                path.display()
            ),
            2,
        );
    }

    let source = fs::read_to_string(path)
        .unwrap_or_else(|error| fail(format!("No se pudo leer '{}': {error}", path.display()), 1));

    match command {
        "expr" => {
            let (expression, diagnostics) = parse_expression(&source);
            if !diagnostics.is_empty() {
                print_diagnostics(&source, &diagnostics);
                process::exit(1);
            }
            match expression {
                Some(ast) => println!("{ast:#?}"),
                None => fail("No se pudo construir el AST.", 1),
            }
        }
        "check" => {
            let (program, diagnostics) = parse_program(&source);
            if !diagnostics.is_empty() {
                print_diagnostics(&source, &diagnostics);
                process::exit(1);
            }

            let mut diagnostics = analyze(&program);
            let resolution = resolve(&program);
            diagnostics.extend(resolution.diagnostics.iter().cloned());
            diagnostics.extend(effects::analyze(&program));
            diagnostics.extend(check_definite_initialization(&program));

            if diagnostics.is_empty() {
                if let Err(hir_diagnostics) = lower_program(&program, &resolution) {
                    diagnostics.extend(hir_diagnostics);
                }
            }

            if diagnostics.is_empty() {
                for graph in build_program(&program) {
                    if let Err(errors) = graph.validate() {
                        diagnostics.extend(errors.into_iter().map(|error| Diagnostic {
                            message: format!("CFG inválido: {error:?}"),
                            span: aflyx::Span::new(0, 0),
                        }));
                    }
                }
            }

            if !diagnostics.is_empty() {
                print_diagnostics(&source, &diagnostics);
                process::exit(1);
            }

            println!("Aflyx: sintaxis, semántica, efectos, HIR y CFG válidos");
        }
        _ => unreachable!("el comando se valida antes de leer el archivo"),
    }
}
