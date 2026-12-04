use std::{io, thread, time::Duration};

fn main() {
    clowers::init().expect("start the Clowers desktop application before the demo");

    println!("Connected to Clowers.");
    println!("Click 'Start recording', then press Enter here to run the demo.");

    let mut input = String::new();
    io::stdin()
        .read_line(&mut input)
        .expect("demo should read from stdin");

    process_order(1_001);

    // Give the background sender time to flush before this short-lived demo exits.
    thread::sleep(Duration::from_millis(250));
    println!("Demo complete.");
}

#[tracing::instrument]
fn process_order(order_id: u64) {
    tracing::info!("order received");
    validate_order(order_id);
    save_order(order_id);
    tracing::info!("order completed");
}

#[tracing::instrument]
fn validate_order(order_id: u64) {
    thread::sleep(Duration::from_millis(75));
    tracing::info!("order is valid");
}

#[tracing::instrument]
fn save_order(order_id: u64) {
    thread::sleep(Duration::from_millis(50));
    tracing::info!("order saved");
}
