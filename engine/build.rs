fn main() {
    // obs.dll is only loaded on first use, which leaves time to install it.
    libobs_bootstrapper::build::emit_windows_obs_delay_load();
    #[cfg(windows)]
    describe_program();
}

/// The icon and the name that Windows shows, in the Task Manager for example.
#[cfg(windows)]
fn describe_program() {
    println!("cargo:rerun-if-changed=../brand/logo/rollback.ico");
    winresource::WindowsResource::new()
        .set_icon("../brand/logo/rollback.ico")
        .set("ProductName", "Rollback")
        .set("FileDescription", "Rollback")
        .compile()
        .expect("adding the icon");
}
