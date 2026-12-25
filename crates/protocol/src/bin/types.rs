fn main() -> std::io::Result<()> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../src/lib/protocol.ts");
    std::fs::write(path, luciveho_protocol::typescript())
}
