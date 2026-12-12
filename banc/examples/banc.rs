//! Lance le banc depuis un terminal, pour les essais : `cargo run -p aria-banc --release --example banc -- --fenetre`.

fn main() -> Result<(), serde_json::Error> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let rapport = aria_banc::passe::executer(&arguments);
    println!("{}", serde_json::to_string_pretty(&rapport)?);
    Ok(())
}
