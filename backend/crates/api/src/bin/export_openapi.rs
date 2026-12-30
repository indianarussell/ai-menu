//! Prints the API description. `npm run api:generate` turns it into TypeScript.

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("{}", api::openapi::json()?);
    Ok(())
}
