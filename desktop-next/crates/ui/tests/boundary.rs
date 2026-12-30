//! As telas não sabem em que sistema rodam: nada de Linux entra em `ui`.

use std::path::Path;

const ALLOWED: [&str; 7] = [
    "async-channel",
    "futures-channel",
    "gpui-kit",
    "omapasswd-next-platform",
    "omapasswd-proto",
    "serde_json",
    "zeroize",
];

/// As raízes dos caminhos dentro de um item e das respostas do daemon.
const JSON: [&str; 6] = ["data/", "fields/", "favorite", "item/", "notes\"", "title\""];

/// O que uma linha de código tem de proibido.
fn forbidden(line: &str) -> Option<&'static str> {
    let code = line.split("//").next().unwrap_or_default().replace("cfg(test)", "").replace("cfg(not(test))", "");
    let lower = code.to_lowercase();
    // Um caminho dentro do JSON do item ("/data/password") não é um arquivo.
    let lower = JSON.iter().fold(lower, |line, root| line.replace(&format!("\"/{root}"), "\""));
    ["cfg(", "cfg!(", "cfg_attr(", "std::os", "\"/", "\"~/", "hypr", "omarchy", "platform::linux", "platform::native"]
        .into_iter()
        .find(|bad| lower.contains(bad))
}

fn dependencies(manifest: &str) -> Vec<String> {
    let section = |line: &str| line.contains("dependencies") && !line.contains("dev-dependencies");
    let mut inside = false;
    let mut found = Vec::new();
    for line in manifest.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = section(line);
            // `[dependencies.nome]`
            if let Some((_, name)) = line.trim_end_matches(']').split_once("dependencies.").filter(|_| inside) {
                found.push(name.to_owned());
                inside = false;
            }
        } else if inside && !line.is_empty() && !line.starts_with('#') {
            found.push(line.split(['.', '=', ' ']).next().unwrap_or_default().to_owned());
        }
    }
    found
}

fn check(dir: &Path) {
    for path in std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()) {
        if path.is_dir() {
            check(&path);
        } else if path.extension().is_some_and(|e| e == "rs") {
            for (n, line) in std::fs::read_to_string(&path).unwrap().lines().enumerate() {
                if let Some(bad) = forbidden(line) {
                    panic!("{}:{}: {bad} não entra em ui", path.display(), n + 1);
                }
            }
        }
    }
}

#[test]
fn the_screens_do_not_depend_on_the_system() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    check(&root.join("src"));
    for name in dependencies(&std::fs::read_to_string(root.join("Cargo.toml")).unwrap()) {
        assert!(ALLOWED.contains(&name.as_str()), "dependência fora da lista: {name}");
    }
}

#[test]
fn the_check_catches_what_it_should() {
    for bad in [
        "use std::os::unix::net::UnixStream;",
        "#[cfg(unix)]",
        "#[cfg(target_os = \"linux\")]",
        "if cfg!(unix) {",
        "let f = \"/proc/self/mem\";",
        "let f = \"~/.config\";",
        "Command::new(\"hyprctl\")",
    ] {
        assert!(forbidden(bad).is_some(), "{bad}");
    }
    assert!(forbidden("#[cfg(test)]").is_none());
    assert!(forbidden("// no Linux, hyprctl responde").is_none());
    let manifest = "[dependencies]\ngpui-kit.workspace = true\nzbus = \"5\"\n[dependencies.libc]\nversion = \"1\"\n\
                    [target.'cfg(unix)'.dependencies]\nnix = \"1\"\n[dev-dependencies]\ntempfile = \"3\"\n";
    assert_eq!(dependencies(manifest), ["gpui-kit", "zbus", "libc", "nix"]);
}
