use chrono::Utc;

fn main() {
    // Get the current UTC date formatted as YYYY-MM-DD
    let build_date = Utc::now().format("%Y-%m-%d").to_string();

    // Pass the value to Cargo as an environment variable
    println!("cargo:rustc-env=BUILD_DATE={}", build_date);

    // Re-run build.rs if Cargo.toml changes (optional optimization)
    println!("cargo:rerun-if-changed=Cargo.toml");
}