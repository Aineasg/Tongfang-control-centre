//! Settings chosen in code.

/// Where the GPU temperature comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpuTempSource {
    /// The NVIDIA library, falling back to `nvidia-smi`.
    Auto,
    Nvml,
    NvidiaSmi,
    None,
}
