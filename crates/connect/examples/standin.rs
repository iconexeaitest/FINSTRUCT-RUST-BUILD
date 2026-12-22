//! Plays TallyPrime (port 9000) and Zoho Books (port 9100) with the synthetic company, so that both connectors
//! can be tried without either program. `cargo run -p finstruct-connect --example standin`
#[path = "../tests/standin/mod.rs"]
mod standin;

fn main() {
    let (tally, zoho) = (standin::tally(9000), standin::zoho(9100));
    println!("Tally stand-in on 127.0.0.1:{tally}, Zoho stand-in on http://127.0.0.1:{zoho}");
    std::thread::park();
}
