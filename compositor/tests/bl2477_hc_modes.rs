//! BL2477: increased contrast turns the compositor's glass materials solid (its display modes), live.
use sankasi_compositor::config::platform_files::{apply_live, DesktopConfig};
use sankasi_compositor::state::DisplayModes;

#[test]
fn bl2477_increased_contrast_makes_the_glass_solid_and_switching_it_off_gives_it_back() {
    let mut modes = DisplayModes::default();
    let mut cfg = DesktopConfig::default();
    cfg.increased_contrast = true;
    apply_live(&cfg, &mut modes, |flag, v| *flag = v);
    assert!(modes.increased_contrast && modes.reduced_transparency, "solid materials with increased contrast");
    cfg.increased_contrast = false;
    apply_live(&cfg, &mut modes, |flag, v| *flag = v);
    assert!(!modes.increased_contrast && !modes.reduced_transparency, "glass again");
    // Reduce transparency alone still does its own
    cfg.reduce_transparency = true;
    apply_live(&cfg, &mut modes, |flag, v| *flag = v);
    assert!(modes.reduced_transparency && !modes.increased_contrast);
}
