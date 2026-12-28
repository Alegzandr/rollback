fn main() {
    // obs.dll is only loaded on first use, which leaves time to install it.
    libobs_bootstrapper::build::emit_windows_obs_delay_load();
}
