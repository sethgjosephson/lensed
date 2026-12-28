// Uniforms the engine derives from the packed scene, and the ghost pre-scale of the rgba16float path.
// Packed tables carry ghost layer values for pre-scale 1 (float32-blendable); a device without it accumulates the ghost layer in rgba16float, so every value drawn into the ghost layer is multiplied by its pre-scale here.

use crate::gpu::{bytes_of_words, scale_fields, words};
use crate::scene::PackedScene;

pub use lensed_pack::uniforms::{grid_params, iris_params, IRIS_EDGE_TEXELS, IRIS_MIPS, IRIS_SIZE};

// Byte sizes of the WGSL structs.
pub const VERTEX_BYTES: u64 = 24;
pub const MESH_BYTES: u64 = 48;
pub const JACOBIAN_BYTES: u64 = 16;
pub const GRID_PARAMS_BYTES: u64 = lensed_pack::uniforms::GRID_PARAMS_BYTES as u64;

// The mesh table with ghost meshes (path above 0) scaled by the ghost pre-scale `k`: color and cap.
// The cap of every mesh is also scaled by the specular share of the lens contamination screen (DustScreen::specular), which the iris mask multiplies into every path's image.
// The mask holds that share at the auto focus wavelength, so the color and the cap of every mesh are also scaled by the share's ratio at the mesh's wavelength (DustScreen::spectral), and the paths lose at each wavelength the light the smudges, hazes, and ridges scatter there.
pub fn meshes(s: &PackedScene, k: f32) -> Vec<u8> {
    let mut bytes = s.meshes.table.0.clone();
    let screen = s.stages.dust.as_ref().and_then(|d| d.screen.as_ref());
    let specular = screen.map_or(1.0, |sc| sc.specular as f32);
    let spectral = screen.map_or(&[][..], |sc| &sc.spectral[..]);
    if k != 1.0 || specular != 1.0 || !spectral.is_empty() {
        let w = words(&bytes);
        for m in 0..(bytes.len() / MESH_BYTES as usize) {
            let mesh = &mut bytes[m * 48..(m + 1) * 48];
            let ghost = w[m * 12 + 1] != 0;
            let wave = spectral.get(w[m * 12 + 2] as usize).map_or(1.0, |&v| v as f32);
            let light = if ghost { k * wave } else { wave };
            if light != 1.0 {
                scale_fields(mesh, 12, &[4, 5, 6], light);
            }
            let cap = light * specular;
            if cap != 1.0 {
                scale_fields(mesh, 12, &[7], cap);
            }
        }
    }
    bytes
}

// A table of `stride` word records with the float words `fields` scaled by `k`.
pub fn scaled(bytes: &[u8], stride: usize, fields: &[usize], k: f32) -> Vec<u8> {
    let mut out = bytes.to_vec();
    if k != 1.0 {
        scale_fields(&mut out, stride, fields, k);
    }
    out
}

// Patches words of a packed uniform.
pub fn patch(bytes: &[u8], values: &[(usize, u32)]) -> Vec<u8> {
    let mut w = words(bytes);
    for &(i, v) in values {
        w[i] = v;
    }
    bytes_of_words(&w)
}
