# Background Remover Guide

**Background Remover** runs local `rembg` in batch mode (`rembg p`) on the CPU to remove image backgrounds without uploading any files online.

---

## ONNX Models

Models are stored separately in `models/background-remover/` next to the application (or in the platform user data directory when launched from read-only paths). Download the desired model in the **Model** tab before running the tool.

- **u2net** (~176 MB) — balanced general-purpose model for most photos.
- **u2netp** (~4.6 MB) — ultra-fast lightweight model for previews and simple subjects.
- **isnet-anime** (~176 MB) — tuned for anime, illustrations, and drawn artwork.
- **u2net_human_seg** (~176 MB) — tuned for portraits and human figures.
- **birefnet-general-lite** (~224 MB) — sharper detail on hair and complex silhouettes (slower on CPU).

> [!TIP]
> Once downloaded, models work completely offline. Unused models can be deleted anytime using the trash button on the model card.

---

## Background Modes & Formats

### Output modes
- **Transparent** — keeps the subject with an alpha channel (`PNG` and `WebP` only).
- **Solid color** — fills the background with a HEX color (`PNG` runs directly via `rembg -bgc` without ImageMagick).
- **Custom image** — composites the cutout over a selected image (requires ImageMagick).
- **Blurred original** — creates a portrait-style blurred backdrop from the original photo (requires ImageMagick).
- **Mask only** — outputs the grayscale segmentation mask (`rembg -om`).

### Output formats
- **PNG** — lossless with transparency; written directly by `rembg` in Transparent, Mask, and Solid modes.
- **WebP** — smaller files with transparency support; quality `100` enables lossless WebP.
- **JPEG** — available only for opaque modes (solid color, custom image, blurred original, mask).

---

## Edges & Mask Refinement

### Alpha Matting (`-a`)
- Refines soft edges such as hair, fur, and semi-transparent boundaries (adds extra CPU time).
- **Foreground threshold (`-af`)** — default `240`; lower values preserve more foreground pixels.
- **Background threshold (`-ab`)** — default `10`; higher values treat more borderline pixels as background.
- **Erode size (`-ae`)** — default `10`; shrinks the transition region along the cutout edge.

### Post-process mask (`-ppm`)
- Applies morphological smoothing to clean up stray noise and jagged borders in the final mask.

---

## Performance & Output Safety

- Batch mode (`rembg p`) loads the selected model **once** for the entire queue, making multi-image runs significantly faster than launching per file.
- Files with identical names from different folders are staged under synthetic names so they never collide or overwrite each other.
