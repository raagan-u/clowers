# CLOWERS

Clowers is a standalone desktop application that observes a running application and shows what its code actually did.

The goal is to help developers understand runtime behavior by displaying the functions, modules, services, database calls, and external requests exercised during a recorded execution. Over time, Clowers will also correlate those observations with Git branches so developers can compare behavior before and after a change.

## Why the name Clowers?

Clowers is named in honor of Hugh Clowers Thompson Jr. During the My Lai massacre, Thompson and his helicopter crew recognized that unarmed Vietnamese civilians were being killed, intervened to protect and evacuate survivors, and reported what they had witnessed. Their actions demonstrated the importance of looking honestly at the evidence, questioning an accepted account when it conflicts with reality, and acting with moral courage.

This project carries that principle into a very different and far less consequential setting: understanding software. Clowers watches a program as it runs so developers can examine what the code actually did, rather than relying only on what they expected it to do. **The name is a dedication, not a comparison to the gravity of the events at My Lai**.

Historical references: [U.S. Army, “My Lai at 50”](https://usacac.army.mil/Article-Library/View-Content?ArtMID=575&ArticleID=1355&PageID=699&PgrID=1586), the [Department of the Army’s My Lai investigation, preserved by the Library of Congress](https://tile.loc.gov/storage-services/service/ll/llmlp/RDAR-Vol-I/RDAR-Vol-I.pdf#page=231), and [“The Forgotten Hero of My Lai: The Hugh Thompson Story”](https://warrantofficerhistory.org/PDF/Forgotten_Hero_of_My_Lai-WO_Hugh_Thompson.pdf) from the Warrant Officer History website.

Clowers reports only what happened during the observed execution. It does not prove that paths which were not exercised are correct.

## How the prototype works

```text
instrumented Rust app -> local WebSocket collector -> Tauri -> React journey
```

- `clowers-client` installs a `tracing` layer, converts spans and events into the shared Clowers protocol, and sends them from a bounded background worker.
- `clowers-collector` accepts local WebSocket clients on `127.0.0.1:7331`, validates protocol versions, and forwards events only while the backend recording gate is open.
- Tauri owns the recording controls and emits accepted events to the window.
- React derives nesting, function duration, and the live journey from span IDs and parent relationships.

The current Rust integration is explicit:

```rust
fn main() {
    clowers::init().expect("connect to Clowers");
    run_app();
}

#[tracing::instrument]
fn run_app() {
    tracing::info!("application started");
}
```

Only instrumented spans and emitted tracing events are visible. This keeps the signal intentional, but it is not complete automatic coverage.

## Exploring Linux uprobes

A future experiment may use Linux uprobes and return probes to observe selected user-space function entry and return points without modifying the target source. This could provide an optional low-level path for binaries with usable symbols.

Uprobes are not part of the current MVP. They are Linux-specific, operate on executable or library offsets, may require elevated tracing permissions, and become harder to map reliably across optimization, inlining, stripped symbols, and changing builds. They also lack the domain meaning supplied by explicit `tracing` spans, so they would complement rather than replace instrumentation. See the [Linux kernel uprobe tracer documentation](https://docs.kernel.org/trace/uprobetracer.html).

## Try the current prototype

Start the Clowers desktop application:

```sh
npm install
npm run tauri dev
```

In another terminal, start the instrumented Rust demo:

```sh
cargo run -p clowers-demo
```

When the desktop app shows **Connected**, click **Start recording**, then return to the demo terminal and press Enter. Clowers will display the tracing spans and events emitted as the demo processes an order.
