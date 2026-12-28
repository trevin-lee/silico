//! The simulation worker the core starts for a solve (ARCHITECTURE.md, Process model).

fn main() -> std::process::ExitCode {
    silico_simulation::worker::run()
}
