//! Software rendering fallback for Linux machines without a GPU (virtual
//! machines, CI, the AppImage catalog test).
//!
//! On such machines the only Vulkan driver is Mesa lavapipe, which GPUI
//! prefers over OpenGL, but under X11 its frames never reach the screen: the
//! window stays black. OpenGL on llvmpipe draws correctly. The process
//! environment cannot be changed safely once running, so the app replaces
//! itself (`exec`) with the Vulkan drivers hidden and GPUI picks OpenGL.

use std::path::Path;

/// Set on the replaced process so the check runs only once.
const MARK: &str = "SVELPIX_SOFTWARE_GL";
/// Vulkan loader variables (old and new name). A user who sets either one
/// keeps full control.
const LOADER_VARS: [&str; 2] = ["VK_ICD_FILENAMES", "VK_DRIVER_FILES"];

/// Replace the process with one that renders through OpenGL when the machine
/// has no GPU. Returns only when nothing needs to change or `exec` failed.
pub fn reexec_if_software_only() {
    let set = |name: &str| std::env::var_os(name).is_some_and(|v| !v.is_empty());
    if !needs_fallback(
        set(MARK),
        LOADER_VARS.iter().any(|v| set(v)),
        has_gpu(Path::new("/dev")),
    ) {
        return;
    }
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    log::info!("no GPU device found: hiding software Vulkan so OpenGL renders the window");
    use std::os::unix::process::CommandExt as _;
    let mut command = std::process::Command::new(exe);
    command.args(std::env::args_os().skip(1)).env(MARK, "1");
    for var in LOADER_VARS {
        command.env(var, "/dev/null");
    }
    // Only returns on failure; the app then starts as before.
    let err = command.exec();
    log::warn!("could not restart with OpenGL rendering: {err}");
}

fn needs_fallback(already: bool, user_override: bool, gpu: bool) -> bool {
    !already && !user_override && !gpu
}

/// A DRM render node (AMD, Intel, Nouveau, virtio GPUs) or the NVIDIA
/// driver's device. Anything else leaves only CPU rendering.
fn has_gpu(dev: &Path) -> bool {
    let render_node = std::fs::read_dir(dev.join("dri")).is_ok_and(|entries| {
        entries
            .flatten()
            .any(|e| e.file_name().as_encoded_bytes().starts_with(b"renderD"))
    });
    render_node || dev.join("nvidia0").exists() || dev.join("nvidiactl").exists()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn falls_back_only_without_a_gpu_or_an_override() {
        assert!(needs_fallback(false, false, false));
        assert!(!needs_fallback(true, false, false), "runs once");
        assert!(!needs_fallback(false, true, false), "user override wins");
        assert!(
            !needs_fallback(false, false, true),
            "a GPU renders natively"
        );
    }

    #[test]
    fn detects_render_nodes_and_nvidia_devices() {
        let root = std::env::temp_dir().join(format!("svelpix-gpu-{}", std::process::id()));
        let dev = root.join("dev");
        std::fs::create_dir_all(dev.join("dri")).expect("temp dir");
        std::fs::write(dev.join("dri/card0"), b"").expect("card");
        assert!(!has_gpu(&dev), "a display card alone does not render");
        std::fs::write(dev.join("dri/renderD128"), b"").expect("render node");
        assert!(has_gpu(&dev));
        std::fs::remove_file(dev.join("dri/renderD128")).expect("cleanup");
        std::fs::write(dev.join("nvidia0"), b"").expect("nvidia");
        assert!(has_gpu(&dev));
        assert!(!has_gpu(&root.join("missing")));
        std::fs::remove_dir_all(&root).expect("cleanup");
    }
}
