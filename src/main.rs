use app::config::StartupConfig;

mod app;
mod engine;
mod worlds;

fn main() {
    let startup = StartupConfig::from_args();
    println!("Startup: {}", startup.summary());
    app::run(startup);
}
