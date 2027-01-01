# form3d-view

The Form family's real-time 3D viewport as a library: pure Rust over wgpu 30 (Vulkan, Metal, Direct3D 12, OpenGL), used first by FormCharacter and later by FormRig, FormSculpt, FormFabric and FormShot. The app's TypeScript UI draws the panels, rails and docks; this crate draws the 3D view. Apache-2.0, Copyright 2026 NodeAgentc, Inc.

## What it does

| Part | What it is |
| --- | --- |
| `Gpu`, `GpuOptions` | opens an adapter (hardware first, a software adapter such as llvmpipe or WARP when allowed) and its device; `Gpu::open` blocks on native, `Gpu::request` is the async form and takes the window's display handle when GL presents to a window |
| `WindowSurface` | a swap chain on a window or a native child view, from anything with a raw-window-handle (`new`) or from raw handles the shell owns (`unsafe from_raw`); picks an sRGB format when there is one |
| `Scene`, `MeshData`, `Material` | meshes with positions, normals, UVs and indices, a transform, a physically based material (base colour, metallic, roughness, reflectance, emission, a UV checker); visibility, pickability, selection and hover |
| `Scene::add_skinned`, `Scene::pose` | a mesh of a form3d `frg_core::Document`, deformed by `frg_drive::preview::evaluate` (linear, dual quaternion, the painted blend, direct delta mush) with joint locals and morph weights, or with the weights the document's drivers give through `frg_drive::apply`. No skinning code lives here (CLAUDE.md law 9, FormRig's law 13) |
| `RigMesh`, `MorphTarget`, `Scene::add_rigged`, `Scene::set_rig` | a mesh that joints and sparse morph targets move on the GPU: linear or dual quaternion, 4 or 8 joints a vertex. A frame sends only joint matrices (world times inverse bind) and morph weights. `Scene::rigged_positions` gives the same pose from the CPU, for picking and cloth; without compute the whole pose is worked out there |
| `TextureData`, `TextureSet`, `Scene::add_texture`, `remove_texture`, `set_textures` | pictures through the mesh's own texture coordinates, with the meaning glTF 2.0 gives them (each multiplies the `Material`): base colour, normal, metalness and roughness, occlusion, emission, alpha cutoff or blend, hidden back faces, a clear coat. Smaller copies are made on the GPU and read with 8x anisotropy. With cutoff or blend, a vertex colour's alpha is opacity |
| `Quality`, `Viewport::set_quality` | shadows from the key light (or the first studio light when the rig is off) cast by meshes and hair, also on the floor; occlusion in creases at half the picture's size; reflections of a studio made from the rig. All off by default; `Quality::full()` is all on |
| `MeshData::tear_line`, `Scene::add_tear_line` | the line of tears along an eyelid's rim; with `clearcoat: 1.0` on the eye it reads as wet |
| `ReadyRig`, `Scene::add_ready`, `share_colors` | the slow part of `add_rigged` made on any thread and shared, with nothing copied |
| `Patch`, `Scene::set_patches`, `drop_pixels` | runs of a mesh's triangles, each in a material and pictures of its own; pixels let go of once the GPU has them |
| `Scene::set_strands_rig`, `StrandsRig` | hair that follows a rigged object's joint, or a transform of the app's, without being built again |
| `Viewport::set_hair_share` | draws only a share of the fibres, each as much wider, while a view moves on a slow machine |
| `Viewport::timings`, `FrameTimings` | what the last frame cost: CPU and GPU milliseconds, triangles, draw calls |
| `Scene::add_strands` | hair guides or any polylines, drawn as line strips shaded from root to tip |
| `Scene::set_colors` | per-vertex colours (linear RGBA) multiplying an object's base colour, for frg-mouth's tints and any painted mesh |
| `Shading`, `Scene::set_shading` | the skin preview (`SkinShading::from_look`: frg-look's curvature lookup and two specular lobes; `skin_vertices` gives per-vertex albedo, oil, wetness, fuzz and shimmer from the regional modifiers and makeup), the eye preview (`EyeShading::from_look`: frg-look's eye texture read from the eyeball's own frame, the iris seen through a refracting cornea computed in the shader), the toon look (`ToonShading`: flat bands, a rim, frg-toon's silhouette and crease outlines for the current view), and since 0.18.0 a tiled material from its maps (`MapShading`: colour, normal, roughness and metalness, projected from three sides in the rest frame `MapShading::frame` gives, so a mesh needs no texture coordinates and the pattern stays on the surface as it is posed) |
| `Fibres`, `Scene::add_fibres` | hair fibres (`Fibres::from_groom` takes frg-groom's, also its brow and lash strands) drawn by the hair pass: camera-facing strips at least a pixel wide whose alpha is the fibre's true coverage, blended over the scene from the innermost strands out, shaded by a three-lobe fibre model (reflection, transmission, internal reflection) with absorption from the fibre colour and self-shadowing and ambient occlusion through a density volume, under a triangle budget that thins them evenly |
| `Viewport::studio`, `StudioLights` | studio light preview in world space: softboxes and key disks as area lights, flags that block them, with or without the style's rig |
| `Camera` | orbit, pan, zoom, frame a box, a turntable, a fly mode (look and move), perspective or orthographic, and the ray through a pixel |
| `Style`, `Studio`, `Light`, `Rgb` | every colour the view uses, passed in from the app's theme tokens (`Rgb::hex("#1e1f22")`): background, grid minor and major lines, the X and Z axes, selection and hover outlines, the key, fill and rim lights, the sky, horizon and ground of the environment term, exposure. The defaults are the dark fallback |
| `Viewport` | the renderer: GGX lighting from the three-light studio rig (following the camera by default) plus a sky and ground environment term, ACES-fit tone mapping, 4x multisampling where the adapter allows, a ground grid with its axes, outline and rim highlight for the selection and the hovered object, strands |
| `Viewport::render_surface` | draws and presents into a `WindowSurface` |
| `Viewport::render_rgba` | draws offscreen and returns premultiplied, sRGB-encoded RGBA8 rows |
| `Viewport::render_view`, `encode` | draws into any texture view the app owns |
| `Viewport::pick` | a one-pixel depth pass under a pick matrix gives the object id and the distance along the ray; the triangle is the ray hit on that object nearest that distance. Returns the object, the triangle, the world point and the distance |

Each `Scene` has its own identity, so one `Viewport` can draw several scenes in turn without mixing their GPU copies. Meshes upload when their revision changes, and a changed shape with the same vertex and index counts is written into the existing buffers, so posing does not reallocate.

## How the frames reach the window

Read from the code as it is on 20 December 2026:

- FormShot does not show wgpu frames in its Tauri window. Its wgpu path tracer (`fsh-render-gpu`) runs in the engine process; the frontend fetches each converged frame as an encoded image from `/api/render/frame` and draws it onto a 2D canvas with `createImageBitmap`. Its interactive preview is a WebGL2 rasteriser in TypeScript, and a browser build runs the tracer through WebGPU in `fsh-wasm`. Its Tauri shell links no wgpu.
- FormCharacter's shell (Tauri 2) opens one `WebviewWindow` on the local backend's URL with an opaque background colour, an overlay title bar on macOS and its own title bar on Linux and Windows; the engine is a Python sidecar. It links no wgpu and has no native view under the web view yet.

form3d-view therefore supports both paths behind one `Viewport`; the shell chooses per platform:

1. **A native child surface under a transparent web view** (`WindowSurface` and `render_surface`): the shell creates a native view or window below the web view, hands its raw handles to `WindowSurface::from_raw`, makes the web view transparent over the 3D area, and forwards pointer input it does not use. This is the path for macOS (a child `NSView` with a `CAMetalLayer` under `WKWebView`, which Tauri's `macOSPrivateApi` transparency allows) and Windows (a child `HWND` below WebView2 with a transparent default background). Full frame rate, no copies.
2. **Rendered frames handed to the web view** (`render_rgba`): the shell renders offscreen and sends the RGBA rows to the web view (a Tauri custom protocol or channel), which draws them on a 2D canvas, as FormShot does with its traced frames. This is the path for Linux: WebKitGTK has no WebGPU, and stacking a foreign Wayland or X11 surface under a transparent WebKitGTK widget in one GTK window is not reliable (Wayland needs a subsurface GTK 3 does not hand out, and WebKitGTK's transparency over native children varies by compositor). It is also the fallback on any platform where the child surface cannot be made, and the path for thumbnails and exports.

Both paths share the scene, the camera, the style and the picking, so switching costs nothing in the app's code. Never a WebGL or three.js path, and no WebGPU inside the web view.

## Example

```
cd form3d && cargo run -p form3d-view --release --example studio -- out.png
```

Renders a built-in scene (a gold sphere with hair guides and a selection outline, a checker-textured block under hover, and a limb bent by frg-drive's dual quaternion skinning) offscreen with whatever adapter exists, writes it as a PNG, and picks the sphere's centre pixel. On a machine without a GPU, Mesa's llvmpipe through the GL backend is enough.

Given the unpacked form3d-bodies data pack as a second argument (or in `FORM3D_BODIES`), the scene also stands four `frg-body` bodies in the contrapposto preset behind the props: MPFB2 at two shapes (1.64 m and 1.86 m) and MHR at two shapes (1.70 m and 1.80 m), each split at its texture seams by `render_mesh`:

```
cd form3d && cargo run -p form3d-view --release --example studio -- out.png /path/to/form3d-bodies-0.1.0
```

`frg-body` is a dev-dependency only: the viewport library itself does not depend on it.

```
cd form3d && cargo run -p form3d-view --release --example rigged -- out.png
```

Poses a creature of 100,000 triangles, 60 joints and 20 morph targets on the GPU, prints how far it is from the CPU's answer and what a frame costs beside `Scene::pose`, and writes a picture.

```
cd form3d && cargo run -p form3d-view --release --example textured -- folder
```

Writes four pictures of textured cloth, tiles, cut-out leaves, glass, lacquer, metal, hair and a wet eye: with every `Quality` part off, with all on, close to the eye, and under one studio softbox.

## Using it

```rust
let gpu = form3d_view::Gpu::open(&Default::default())?;
let mut viewport = form3d_view::Viewport::new(&gpu, style_from_tokens(), Default::default());
let mut scene = form3d_view::Scene::new();
let body = scene.add_skinned("body", document.clone(), 0, form3d_view::SkinMethod::Blended, Default::default())?;
scene.pose(body, &locals, None)?;
let frame = viewport.render_rgba(&gpu, &scene, &camera, width, height)?;
```
