use std::{env, fs, process};

use aflyx::{Diagnostic, parser::parse_expression, program::parse_program, semantic::analyze};

fn print_diagnostics(source: &str, diagnostics: &[Diagnostic]) {
    for diagnostic in diagnostics {
        let offset = diagnostic.span.start.min(source.len());
        let prefix = &source[..offset];
        let line = prefix.bytes().filter(|b| *b == b'\n').count() + 1;
        let column = prefix.rsplit('\n').next().unwrap_or("").chars().count() + 1;

        eprintln!(
            "error[{line}:{column}]: {} (bytes {}..{})",
            diagnostic.message, diagnostic.span.start, diagnostic.span.end
        );
    }
}

fn usage() {
    eprintln!("Aflyx compiler {}", env!("CARGO_PKG_VERSION"));
    eprintln!("Uso:");
    eprintln!("  aflyx --version");
    eprintln!("  aflyx expr <archivo.aflyx>");
    eprintln!("  aflyx check <archivo.aflyx>");
}

fn main() {
    let args: Vec<String> = env::args().collect();

    if args.get(1).is_some_and(|a| a == "--version" || a == "-V") {
        println!("Aflyx compiler {}", env!("CARGO_PKG_VERSION"));
        return;
    }

    if args.len() != 3 {
        usage();
        process::exit(2);
    }

    let source = match fs::read_to_string(&args[2]) {
        Ok(source) => source,
        Err(error) => {
            eprintln!("No se pudo leer '{}': {error}", args[2]);
            process::exit(1);
        }
    };

    match args[1].as_str() {
        "expr" => {
            let (expression, diagnostics) = parse_expression(&source);

            if !diagnostics.is_empty() {
                print_diagnostics(&source, &diagnostics);
                process::exit(1);
            }

            match expression {
                Some(ast) => println!("{ast:#?}"),
                None => {
                    eprintln!("No se pudo construir el AST.");
                    process::exit(1);
                }
            }
        }
        "check" => {
            let (program, diagnostics) = parse_program(&source);

            if !diagnostics.is_empty() {
                print_diagnostics(&source, &diagnostics);
                process::exit(1);
            }

            let semantic_diagnostics = analyze(&program);

            if !semantic_diagnostics.is_empty() {
                print_diagnostics(&source, &semantic_diagnostics);
                process::exit(1);
            }

            println!("Aflyx: sintaxis y semántica válidas");
            println!("{program:#?}");
        }
        _ => {
            usage();
            process::exit(2);
        }
    }
}
