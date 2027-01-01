# HASHOUT_LOG · form3d-view

Context log for what form3d 0.14.0 and later add to `crates/form3d-view`. The reasons for 0.2.0 to 0.4.0 stay in `form3d/HASHOUT_LOG.md` (crates/form3d-view section). Newest entry first within each section.

## Table of contents

- src/rig.rs, src/shaders/rig.wgsl, src/timing.rs, src/device.rs · rigged meshes posed on the GPU; frame timings (form3d 0.19.0)
- src/shadow.rs, src/occlusion.rs, src/light.rs, src/environment.rs · shadows, occlusion, the reflected studio, the film curve, wet eyes (form3d 0.19.0)
- src/texture.rs, src/scene.rs, src/render.rs · pictures through the model's own coordinates (form3d 0.19.0)
- src/look.rs, src/render.rs, src/shaders/mesh.wgsl · tiled materials from maps (form3d 0.18.0)
- src/hair.rs, src/shaders/hair.wgsl · hair lit at its points, and half of it while a view moves (form3d 0.19.0)
- src/shadow.rs, src/shaders/ground.wgsl · the floor lies under what stands on it (form3d 0.19.0)
- src/hair.rs, src/shaders/hair.wgsl · the hair pass (form3d 0.16.0); its patent check
- src/scene.rs, src/render.rs · per-vertex colour and one viewport across scenes
- Cargo.toml, README.md · the crate's version and what it now does

## src/hair.rs, src/shaders/hair.wgsl · hair lit at its points, and half of it while a view moves
- refers-to: src/hair.rs :: Volume::reached, HairPass::light, set_share; src/render.rs :: Viewport::set_hair_share, rig; src/light.rs :: LightSet::new; src/shaders/hair.wgsl :: vs_hair, optical_depths
- kind: decision
- logged: v0.19.0 · 2027-01-01

Each pixel of each strand walked nine steps through the density grid toward each of three lights, worked out three scattering lobes for each and took up to sixteen shadow taps, and strands lie ten deep. On llvmpipe that was 1.0 of a frame's 1.2 seconds. A strand's place, direction and colour change only along it and its points are about a centimetre apart, so all of this is now done at the points and the pixel holds coverage and the film curve. No point of a straight style differs by more than 16 of 255; curls, which bend at most 18 degrees between points, look the same side by side.

The walk is done once for the whole grid, at twice its cell width, on the processor: every cell steps to the same places beside it, so a step is a sum over rows, a few milliseconds for a head of long hair. It is done again when a light turns more than a quarter of a degree against the hair, which with lights that follow the camera is each turned frame. A byte holds the light let through to the power 0.4, so depths up to 13 fit.

`set_hair_share` leaves out strands by the random number each already carries and draws the rest as much wider, so nothing is built or sent again and the hair covers the same. Brows and lashes keep all of theirs. The shadow map keeps all strands, so a shadow does not change when the view comes to rest.

On this machine, a dressed woman with long hair at 960 by 760, whole frames: 1,430 to 540 ms from afar and 2,970 to 830 ms close up.

## src/shadow.rs, src/shaders/ground.wgsl · the floor lies under what stands on it
- refers-to: src/shadow.rs :: fit (low); src/light.rs :: LightRows::low; src/shaders/ground.wgsl :: vs_ground; src/shaders/mesh.wgsl :: fs_touch
- kind: decision
- logged: v0.19.0 · 2027-01-01

The shadow sheet lay half a millimetre under zero, a tenth of a millimetre under the top of an app's podium, and broke through it as black specks. It is two millimetres lower now, and where something visible reaches below zero (a podium, at most 10 cm) it lies under that, so the podium's own shadow and the character's fall on the ground it stands on.

## src/shadow.rs, src/occlusion.rs, src/light.rs, src/environment.rs · shadows, occlusion, the reflected studio, the film curve, wet eyes
- refers-to: src/light.rs :: Quality, LightSet, LightRows, Mark, send; src/shadow.rs :: fit, ShadowPass; src/occlusion.rs :: Occlusion; src/environment.rs :: dome; src/render.rs :: Viewport::set_quality, lighting, caster, things; src/hair.rs :: HairPass::cast; src/mesh.rs :: MeshData::tear_line; src/scene.rs :: Scene::add_tear_line; src/shaders/light.wgsl, occlusion.wgsl, ground.wgsl, common.wgsl :: filmic; src/shaders/mesh.wgsl :: coated
- kind: decision
- logged: v0.19.0 · 2026-12-31

Everything here is off in a new viewport, and with it off each new factor in the shader is exactly one or zero. The film curve has no switch of its own: it comes with the reflections, because a field added to `Quality` would break the apps that write it out in full, and bright reflections are what the old curve clips.

Shadows: one map, fitted each time to the visible things narrowed to what the camera is turned to, so a face gets the whole map. When the picture takes in the floor the map widens to the whole height, or the shadow on the floor would be a cut-off hand. Each of the sixteen taps moves its depth along the receiver's own plane, which lets the edge be wide without acne and without a large bias; a tap pattern that starts at the rim lets a pixel that is wholly lit or wholly dark stop after five. Hair goes into a map of its own at half the width: it is already shadowed by its density grid, so it reads only the meshes' map, and meshes read both. A strand is far thinner than a texel there, so as many strands are kept as their true width covers, drawn one texel wide. The passes are drawn again only when the fingerprint of what they show changed: objects, poses, pictures, light, camera.

The floor has no mesh, so shadow on it is a clear dark sheet half a millimetre under y = 0, which a real floor mesh hides. Where feet touch, a 256 pixel picture from below holds how near the lowest surface is. The fill and rim lights cast nothing, so they are dimmed by the occlusion instead, the rim twice, or they would shine inside mouths and sleeves.

Occlusion: normals and depth at half size, depth split into a step and a share because half floats are too coarse for millimetres at three metres; twelve taps on a spiral, sixteen turns of it in a four by four pattern, and one smoothing pass of that same size, so the pattern cancels exactly. The radius follows the view's height: creases of a face close up, limbs from afar.

Reflections are worked out and not looked up: the rig's lights as soft-edged panels, whose blurred edge has a closed form, over the sky and floor the style already has, and the light gathered by matte surfaces as three numbers a colour. That costs no texture, follows a light the moment it moves, and stays sharp in an eye at any zoom; a cube map would have to be made again for each change of colour. On rough surfaces the panels fade out, since the lights' own highlights already cover that range and both together turned red felt grey.

The film curve is Uchimura's (a toe, a straight middle, an exponential shoulder; "HDR theory and practice", CEDEC 2017), part per channel and part on the brightest channel so strong colours keep their hue.

Wet eyes: the clear coat has its own smooth lobe and its own reflection over whatever lies below and takes that light away from it. `tear_line` is a strip with a hollow section, so it catches a thin bright line from almost any side, as real tears do.

One web search on 31 December 2026 for claims on screen-space occlusion; not a full search. US 8,698,805 (volumetric obscurance) and US 9,111,393 (sampling a hierarchical depth map) came up; their claims could not be opened and read. This pass keeps no hierarchy of depth maps and integrates no volume. Somebody should read both before a release.

## src/shaders/common.wgsl, src/shaders/mesh.wgsl · one tone curve again, and a softer light on skin
- refers-to: src/shaders/common.wgsl :: tonemap; src/shaders/mesh.wgsl :: shade (sleek, the rim on skin)
- kind: decision
- logged: v0.19.0 · 2027-01-01

The film curve that came with the reflections (see the entry on shadows and reflections) is gone. Part of it kept each colour's hue as it got brighter, so skin went orange and pink where the old curve lets it pale to beige, and its lifted darks laid grey over cloth, felt and hair. Side by side on a realistic woman and man, two stylized people and an MHR body the old curve was better in every picture, and it holds the reflections well enough.

On skin the rim light is 0.6 as strong, always broad, and has no oily second lobe: with it the arms had a hard white edge. The oily lobe's roughness runs from 0.25 to 0.95 instead of 0 to 1, since a point light on a nose stands for a lamp of some size. A lower value in a look is still shinier, and wet skin is as sharp as before. This shows with every `Quality`.

## src/rig.rs, src/scene.rs, src/shaders/mesh.wgsl · rigs made ready elsewhere, and creases that turn away
- refers-to: src/rig.rs :: ReadyRig, RigMesh::influences, Skin::new; src/scene.rs :: Scene::add_ready, share_colors; src/shaders/mesh.wgsl :: shade (above, face)
- kind: decision
- logged: v0.19.0 · 2027-01-01

`add_rigged` packed every point on the thread that draws: 1.8 s for 770,000 points, in which the window stood still. `ReadyRig` is that work as a value of its own, so an app does it where it loads, for several meshes at once, and a clip or a second view shares it. `add_ready` and `share_colors` copy nothing.

Where a lip folds into the mouth the smooth normal points away from the eye while the triangle still faces it. Such a point shone as if seen edge on, with the grey of the room: a ragged light line along the lips. The normal is now leaned until it is edge on, and what is reflected fades where the reflected ray runs into the triangle itself. A surface whose normals agree with its triangles looks as before.

## src/scene.rs, src/render.rs, src/texture.rs · several materials on one mesh, and pictures that leave memory
- refers-to: src/scene.rs :: Patch, Object::patches, Scene::set_patches, Scene::drop_pixels; src/render.rs :: worn, Draw, Viewport::objects, draw_mesh; src/texture.rs :: Textures::sync
- kind: decision
- logged: v0.19.0 · 2027-01-01

A character's file often has one mesh in five materials. Cut into five objects it would be posed, picked, lit up and given live cloth five times, so a mesh stays one object and runs of its triangles name their material. Each run is a draw of its own with its own row of values and its own pictures, and every pass (shadow, occlusion, picking) already went through the same list of draws. A run always wears its set, so `double_sided` false hides backs there too. Triangles that no run names are not drawn.

`drop_pixels` exists because ten pictures of 4096 square are 640 MB beside the copy the GPU holds. The scene does not do it by itself: a clone of the scene, or a second viewport, would have nothing to send.

## src/texture.rs, src/scene.rs, src/render.rs · pictures through the model's own coordinates
- refers-to: src/texture.rs :: TextureData, TextureSet, Textures; src/scene.rs :: Scene::add_texture, remove_texture, set_textures, Object::textures, Object::dressed; src/render.rs :: Shown, Wear, wear, ensure_worn, draw_worn; src/shaders/mips.wgsl; src/shaders/mesh.wgsl :: shade, bent, fs_cutout
- kind: decision
- logged: v0.19.0 · 2026-12-31

Pictures belong to the scene and are named by id, so ten objects can wear one. They hang on the object beside its shading, not as a new shading mode, so a skin or an eye can wear them too; a tiled material cannot, since its coordinate slot carries the projection's shares. `dressed` is a clock of its own: new pictures make a new bind group and never send the mesh again. Each picture is uploaded once and its smaller copies are drawn on the GPU, averaged in linear light and weighted by alpha, so the colour hidden behind a leaf's cut-out does not bleed into its edge.

The values mean what glTF 2.0 says they mean: each picture multiplies the material. The one thing that differs from a derived default is `normal_scale`, which starts at 1, because a map that is set and then drawn flat is never what was wanted. The tangent frame comes from screen derivatives, as for the tiled material, so mirrored coordinates need no handedness and a pose needs no tangents skinned.

`double_sided` false hides back faces only on an object that wears a set; everything else keeps drawing both sides, as before. Cut-outs use alpha to coverage with the alpha sharpened by its own slope where there are samples, and a plain test where there are none. Clear surfaces are sorted by object, draw their far side first, write no depth, and keep their shine at full strength however clear they are.

## src/rig.rs, src/shaders/rig.wgsl, src/timing.rs, src/device.rs · rigged meshes posed on the GPU; frame timings
- refers-to: src/rig.rs :: RigMesh, MorphTarget, StrandsRig, Skin, Smooth, Rig, RigPass; src/shaders/rig.wgsl :: cs_rig; src/timing.rs :: FrameTimer, FrameTimings; src/device.rs :: limits, Gpu::compute; src/scene.rs :: Object::reshaped, Object::positions, Scene::add_rigged, set_rig, rigged_positions, set_strands_rig, strands_moved; src/render.rs :: Viewport::timings, set_rig_on_cpu, drawn_positions; src/hair.rs :: GpuHair::moved
- kind: decision
- logged: v0.19.0 · 2026-12-31

One compute pass writes posed positions and normals into the vertex buffers every pipeline already binds, so the draws, shadows and picking need no second shader. Four storage buffers and one uniform, the least every compute adapter has: the rest mesh and the morph entries share one buffer of words, the pose buffer holds the joint rows (three a joint, or two for a dual quaternion) with the morph weights behind them. Morphs are gathered by vertex, not scattered by target: no atomics, and a vertex reads only what moves it. An object whose pose did not change sends nothing, a hidden one waits until it shows.

The CPU twin reads the same packed words and does the same steps, so it serves adapters without compute, picking and cloth. It runs when somebody asks, once a pose. Bounds of a rigged object come from a box per joint, which is loose but costs nothing per vertex.

Law 9, read against this: a vertex blends linearly or as dual quaternions, one or the other for the whole mesh, from the same rest vertex. No phases one after the other, no joint classes for scale, no compensation matrix, no support joint, no centre of rotation, no delta mush here. `rotation` takes a joint's axes at unit length, as frg-drive does. No new patent search was made, since the two methods are frg-drive's own.

Normals turn by the joint matrices without their inverse transpose, as in frg-drive, so both paths shade alike; a joint scaled unevenly shades a little wrong in both. A morph target without normals gets them worked out when it is added: vertices at one place with one normal count as one, so texture seams stay closed and hard edges stay hard.

`Object::reshaped` is apart from `revision`, so a new shape sends positions and normals and not the colours, coordinates and indices again. `set_shape` on a rigged object, for live cloth, shows until the next `set_rig`.

Hair that follows a joint keeps its buffers and density grid as built; the vertex shader moves the fibres and the light is turned back into the built frame for the grid. Guide lines are few and are written again.

Checked with `examples/rigged.rs` on llvmpipe (100,000 triangles, 51,534 vertices, 60 joints, 20 morphs): the GPU is at most 0.0005 mm from its twin and 0.0006 mm from frg-drive, in both blends, with 4 and 8 joints a vertex; also after a shape set over the pose and after new colours. The CPU's part of a frame, pose, upload and record, is 0.10 ms against 13.6 ms for `pose` as it was. 2,400 hairs that follow a joint cost 2.2 ms, nearly all of it the hair pass's 1,300 or so sorted draw calls, against 24 ms built again.

GPU time is two timestamps, from the rig pass to the end of the main pass, read a frame or more late so nothing waits. The device now asks for compute limits and the timer where the adapter has them.

## src/look.rs, src/render.rs, src/shaders/mesh.wgsl · tiled materials from maps
- refers-to: src/look.rs :: MapShading, MapShading::frame; src/scene.rs :: Scene::set_shading; src/render.rs :: tiled_view, halved, views_bind, same_images, look_rows, Viewport::upload_mesh, sync; src/shaders/mesh.wgsl :: tiled, tiled_side, fs_mesh mode 4
- kind: decision
- logged: v0.18.0 · 2026-12-30

FormCharacter's garments, drapes and accessories have no texture coordinates (its clothes are grown from the body's surface), and FormMaterials gives tiled maps with a size in metres. So the material is projected: three axis projections in the rest frame, weighted by the sixth power of the rest normal's parts, which keeps the blend band narrow (about 15 degrees each side of the diagonal). The rest frame goes to the shader per vertex and not per object, because the mesh that is drawn is already posed: `rest` uses the vertex slot skin uses for its oil and wetness, the two shares use the texture coordinate slot, so no vertex layout, pipeline or bind group layout changed and the standard path is the same code. Picture coordinates: u along x (z on the sides), v down along y; on faces that look back the picture is mirrored, which a repeating cloth does not show.

The normal map has no tangents to work with, so the tangent frame comes from the screen derivatives of the world position and of the projected coordinates, per projection (the cotangent frame, a published method: Mikkelsen 2010, "Bump mapping unparametrized surfaces on the GPU", and Schuler's version in GPU Pro). It follows the pose without any skinning of tangents. Green is up (the OpenGL way), as FormMaterials writes it; checked on a studded tile under the top light, where the studs stand out.

Two pictures per material: colour (sRGB), and one packed picture (normal x and y, roughness, metalness), which fits the two texture slots the look bind group already has; the normal's z is rebuilt. Ambient occlusion and height are not drawn; at the size of a weave they do not read. Pictures get their mip chain on the CPU (box filter; colour averaged after squaring, close enough to linear) and a repeat sampler with 8x anisotropy. A picture larger than the adapter allows is halved until it fits.

The look cache compared the address of the picture an object showed. A dropped picture's address can be handed to the next one of the same size, and then the old texture stayed. The cache now holds the `Arc`s themselves and compares them with `Arc::ptr_eq`.

Checked on llvmpipe with FormMaterials' tartan blanket and studded tile on a sphere, a cuboid and an open tube.

## src/hair.rs, src/shaders/hair.wgsl, src/shaders/mesh.wgsl · far hair behind near hair; the back of long hair; a matte scalp
- refers-to: src/hair.rs :: Patch, Piece, gather, HairPass::draw, LAYERS, SECTORS, ROOT_HEIGHT; src/shaders/hair.wgsl :: light, fs_hair; src/shaders/mesh.wgsl :: fs_mesh; src/scene.rs :: Scene::set_colors
- kind: fix
- logged: v0.16.0 · 2026-12-21

Seen on long layers from behind: a black block under the nape with a hard top edge, and light locks that ended in a flat cut. Three causes. (1) The static draw order below is right only for hair on the viewer's side: hair on the far side (front locks seen from behind) was as unoccluded as the near hair, so it was blended over it and then clipped by the neck and shoulders, which made the flat cuts. Strands are now cut into pieces of eight spans (sharing vertices), indexed by layer, by 20 sectors round the head and by rise; each frame the few thousand index runs are ordered: those facing away from the eye first, outer layer to inner, then those facing it, inner to outer. No strand is sorted per frame. Sorting small cells of space by distance was tried first and rejected: each cell's inner hair was drawn over its neighbour's outer hair and the cells showed as blocks. (2) The layer was only how open a place is, and the nape's own short under-hair lies in more open space than the hair hanging over it; the layer now adds 0.7 of the root's height on the scalp, since hanging hair covers what is rooted below it. (3) The test that shades hair on the far side of the head took hair below the head as facing down, away from every light; its direction now ignores how far below the roots a point is. The tinted diffuse part also keeps at least 0.24 and the occlusion 0.3, which stand for the light many strands scatter between them, so shaded hair keeps its strands. Separately, a vertex colour's alpha, unused until now and 1 everywhere, scales the surface's gloss: the scalp in a part, lit by the rim light at a grazing angle, shone white between the hair.

The first lobe: near-black hair showed no strands, since only the white surface lobe is left once the fibre absorbs the rest, so its weight is 0.23 (was 0.16). That brought out glints on the outer ends of the brows and a white band along the top of clipped hair, which are the lobe at a grazing angle, where the division by cos^2 of the difference angle and the Fresnel term both run away on a fibre seen end on: the cosine is held at 0.6 or more and the Fresnel term at 0.2 or less. The brows had a second cause: the test for hair on the far side of the head measures from the mean root, which for brows and lashes lies on the face, not in the head, so the rim light behind the head lit them; a set of fibres whose roots span under 6 cm in some direction now takes the middle of the surface within 12 cm instead (`body_behind`).

One web search on 21 December 2026 for claims on this draw order; not a full search. It brought up one patent not in the check below, Soul Vision Creations US 10,832,493 B2 (priority 2019, listed active): its three independent claims need a hairstyle transparency map whose inner pixels are made more opaque, and two blending passes split by an opacity threshold; this pass has no map, changes no opacity and blends once. Electronic Arts US 11,551,387 B2's depth clusters of hair segments are not used (the order is by fixed layer and side, not by depth).

## src/hair.rs, src/shaders/hair.wgsl · the hair pass
- refers-to: src/hair.rs :: HairPass, HairData, Volume; src/shaders/hair.wgsl :: vs_hair, fs_hair, scatter, absorption, optical_depth; src/render.rs :: Viewport::hair, encode, sync; src/ribbon.rs; Cargo.toml :: version
- kind: decision
- logged: v0.16.0 · 2026-12-21

Round 5's bar: a published hair model with melanin colour, root-to-tip variation, an occlusion or shadow term, thin anti-aliased strands. Fibres now go through their own pass; the ribbon pipeline stays for the toon outlines, and `RibbonBuffers::fibres` (crate-private) is gone. Geometry: two vertices per point as before (36 bytes: position, tangent, signed radius, colour as unorm8 of its square root, root-to-tip and a per-strand random as unorm16), turned to the camera in the vertex shader; the strip is drawn at least one pixel wide plus half a pixel, and its alpha is a one-pixel edge ramp times the true width over the drawn width, so a 0.07 mm fibre 0.2 pixels wide contributes a fifth of a pixel. Strips that turn more than 18 degrees a span are subdivided (Catmull-Rom, up to three times) so curls stay round. Blending: premultiplied over the opaque scene with depth tested, not written; strands are drawn from the most occluded (inside the hair) to the least, a static order valid from every side (the layered order of Scheuermann, "Practical real-time hair rendering and shading", SIGGRAPH 2004 sketch). Alpha-to-coverage, the 0.14.0 choice, gives identical masks to fibres of equal coverage, so overlapping thin fibres never filled a pixel and hair over skin read as half transparent. Random sample masks were rejected: US 8,659,616 B2 (NVIDIA, active to 2032) claims choosing sample subsets at random by opacity. Buffers are split into chunks of two million vertices (a single buffer passed the adapter's 256 MB limit on long curls).

Shading per pixel for each of the rig's three lights: Marschner, Jensen, Cammarano, Worley and Hanrahan's three lobes ("Light scattering from human hair fibers", SIGGRAPH 2003): longitudinal Gaussians round the half angle shifted by the cuticle tilt (3 degrees; R by -2 tilt, TT by +tilt, TRT by +3 tilt, widths b, b/2, 2b with b 0.2 rad), azimuthal terms with Fresnel at index 1.55 (R as cos(phi/2) F, TT as a Gaussian round phi = pi times (1 - F)^2 T, TRT as (1 - F)^2 F T^2 spread over phi), divided by cos^2 of the difference angle. Absorption comes from the fibre colour by Chiang, Bitterli, Tappan and Burley's colour-to-absorption fit ("A practical and controllable hair and fur model for production path tracing", EGSR 2016), on the colour pulled a third toward its grey, and the transmittance path is taken long (20 over cos theta_t) because this pass has no multiple bounces to darken it: a shorter path lit dark brown hair ginger. Multiple scattering is a tinted diffuse term by the colour. The colour is frg-groom's: from melanin, redness and dye with tip lightening, so root-to-tip and melanin variation come in per vertex; the root is darkened slightly. Shadow: the fibres are splatted into a density grid (about 84 cells across the groom, projected fibre area per volume, blurred once), uploaded as a 3D texture; each pixel marches nine steps of two cells toward each light, and the transmittance is exp(-tau times the shadow strength 0.35 times (1 - 0.75 sqrt(colour))), light hair letting more through; the tinted diffuse part uses a third of tau. The volume holds only hair, so hair behind the skull or on the back was lit through the head and body, and the march's straight cells left bright flaps with square edges; light is now also scaled by smoothstep(-0.35, 0.15) of the light direction against the direction from the mean root (about the head's centre) to the fibre, so the head and body shade the hair on their far side (the tinted diffuse part by its square root). Ambient occlusion: per cell, the mean transmittance to the grid's edge over the six axis directions (upward counted double), from prefix sums along each axis, sampled per pixel; it scales the colour from 0.75 to 1 (a stronger term left the hair lying on the back of the skull as a dark disc behind the outer layer). Our constants, tuned by looking at the library renders on llvmpipe.

Patent check (21 December 2026, Google Patents through web search and fetch; an engineering record): Disney US 8,674,988 B2 (artist controls for R, TT and TRT lobes; listed expired, fee related); Pixar US 7,327,360 B2 (normals from hair densities; expired); Intel US 8,797,323 B2 (adaptive volumetric shadow map node removal; expired, fee related; we keep no per-pixel transmittance function and remove no nodes); JD.com US 12,437,450 B2 (three transparency passes split by light-facing pixels and weighted; ours is one blended pass); Electronic Arts US 11,551,387 B2 (active; tile buckets and depth clusters of hair segments; ours is hardware rasterisation of strips); NVIDIA US 8,659,616 B2 (active; stochastic sample subsets; not used). No claim found on Marschner-style lobes, colour-to-absorption fits, density grids marched toward a light or a static inner-to-outer draw order.

## Cargo.toml, README.md · the crate's version and what it now does
- refers-to: Cargo.toml :: package.version, dependencies; README.md :: What it does
- kind: decision
- logged: v0.14.0 · 2026-12-20

form3d's own crates carry the pack version they last changed in, so form3d-view moves from 0.2.0 to 0.14.0. Its library now depends on frg-look (skin and eye previews), frg-toon (outlines) and frg-groom (fibres), all workspace crates with no new crates.io package, so `pack.py` and the notices are unchanged; frg-groom brings frg-body and frg-facesolve into the viewport's build, which the apps that draw hair link anyway. Every addition is additive (law 7): new types, new `Scene` methods, new fields only on `Object` and `Strands` (which apps cannot build themselves) and a new public field on `Viewport`; `MeshData`, `Material`, `Style` and `Studio` are unchanged, and the studio example renders and picks as before. The standard shading path is the same code; only the three new modes and the area lights (none unless set) take other branches.
- src/look.rs, src/shaders/mesh.wgsl · skin, eye and toon shading previews
- the rendering patent check
- src/ribbon.rs, src/shaders/ribbons.wgsl · hair fibres as camera-facing strips
- src/render.rs · the toon pass's outlines from frg-toon
- src/studio.rs, src/shaders/mesh.wgsl · studio light preview: softboxes, key disks, flags

## src/studio.rs, src/shaders/mesh.wgsl · studio light preview: softboxes, key disks, flags
- refers-to: src/studio.rs :: StudioLights, AreaLight, AreaShape, Flag, rows; src/render.rs :: Viewport::studio, frame_bytes; src/shaders/common.wgsl :: Frame; src/shaders/mesh.wgsl :: area_lights, area_light, flag_shadow
- kind: decision
- logged: v0.14.0 · 2026-12-20

Spec 6 lists studio lights (softbox, key disk, flags) among the renderer's parts and the plan gives form3d-view their preview; FormShot renders them for real. `Viewport::studio` (a new public field; `Style` keeps its fields, law 7) holds up to four area lights and four flags in world space, aimed by a target point; the frame uniform carries them as rows after the existing fields (46 rows in all). With area lights and `keep_rig` off, the style's three-light rig is switched off so the setup reads as it will in the render. Diffuse: each light is a fixed 3 by 3 grid of points on its face (a polar grid on a disk), each point's contribution its cosine at the light over the squared distance times its share of the area, tested against every flag by a segment and rectangle intersection, so flags cast soft-edged shadows from large lights; skin shading takes each point through its curvature lookup like the rig's lights. Specular: the point of the light nearest the reflected view ray (clamped to the rectangle or disk) with the lobe widened by the light's size over twice its distance and renormalised (a2 over the widened a2), tested against the flags at that point. A per-pixel jittered grid was tried and rejected: with nine points on a light close to the body the noise covered the whole figure; the fixed grid shows steps only inside flag penumbrae. Rendered on llvmpipe and looked at: an MPFB2 body with skin shading, a grey ball and a floor under the default rig, under a 1.2 by 1.6 m softbox from the front left and a 0.25 m disk rim from behind right (falloff across the floor, soft shading), and with a 1.2 by 1.0 m flag cutting the softbox off the lower body and part of the floor.

## src/render.rs · the toon pass's outlines from frg-toon

### square corners and a lift in pixels (S-formshot-009)
- refers-to: src/render.rs :: Viewport::outlines, OUTLINE_CORNER_COS; src/shaders/ribbons.wgsl :: vs_ribbon
- kind: fix
- logged: v0.15.0 · 2026-12-21

S-formshot-009 showed a toon cube's ink leaning, kinked and cutting across the top face in FormShot. Rendered here first (scratch program, the issue's cube: 0.12 m at (0.22, 0.06, 0), seen from above and to the side): frg-toon gives exactly the expected lines (a closed silhouette of 6 edges and 3 visible creases, every point a cube corner), and form3d-view draws them on the edges. The picture in the issue is FormShot's CPU viewport, which turns authored strands into fibre curves resampled by arc length to one point count per strand (`fsh-scene` `FibreCurves`, "every strand resampled by arc length to the same number of segments"): a closed six-corner silhouette resampled that way loses its corners, which is exactly the leaning, kinked and cross-face ink. That is FormShot's to fix (moved to its lane, noted in the round's notes). Two smaller faults were found here and fixed: a strip's vertex at a corner was oriented by the next segment only, so at a right angle the previous segment's quad pinched to a point (a notch at every cube corner at 6 px); now an outline is cut into separate strips wherever it turns by more than about 30 degrees (`OUTLINE_CORNER_COS`, 0.87). And the lift toward the viewer was a fixed share of the camera distance (0.15 %), which at grazing faces next to a silhouette could leave the inner half of a thin line under the surface; pixel-wide ribbons are now also moved toward the eye by their width plus 2 pixels' worth of depth, measured at the point in the shader, so the depth test keeps them at any distance. Fibre ribbons (positive widths) are unchanged. Renders: /home/claude/shots5/engine/S-formshot-009.png (2 px, default ink; the silhouette is near-black on the near-black default background by the theme's colours) and the red 2, 3 and 4 px checks in the round's scratch folder: every edge drawn, straight, corners square.

### clippy at the pinned toolchain
- refers-to: src/mesh.rs :: Mesh::check, Mesh::compute_normals; src/pick.rs; src/render.rs :: Viewport::encode, Viewport::render_view, Viewport::pick
- kind: fix
- logged: v0.15.0 · 2026-12-21

The integrator ran `cargo clippy -- -D warnings` (Rust 1.99.1, `rust-toolchain.toml`) on every crate 0.15.0 changed. Triangle walks take `as_chunks::<3>()` instead of `chunks_exact(3)` (same triangles), the index count check uses `is_multiple_of`, and `encode`, `render_view` and `pick` keep their argument lists under an allow, because the apps call them as they are (law 7). Same frames. CI does not run clippy; the release does.

### the pass
- refers-to: src/render.rs :: Viewport::outlines, topologies, outline_ribbons, encode; src/look.rs :: ToonShading
- kind: decision
- logged: v0.14.0 · 2026-12-20

The look lane left `frg_toon::lift` and the outline extraction ready for this pass. Every visible object with toon shading and an outline width gets frg-toon's silhouettes and creases (sharper than `crease_deg`, 70 degrees by default; boundaries and region borders off, visible side only) for the current camera each frame, since silhouettes move with the eye; the welded `Topology` is built once per mesh layout (vertex and index counts) and kept, the lines are taken from the object's current shape in world space, lifted toward the viewer by 0.15 % of the camera distance (frg-toon's `lift`) and drawn through the fibre strip pipeline with a negative width, which it reads as pixels and unlit colour, so lines keep the same screen width at any distance and the depth test hides lines behind the head. frg-toon's inverted hull stays available to apps; the screen-width lines were chosen because the hull's width changes with distance and breaks at creases. First looked at against the dark default background, where the outer silhouette (ink 30, 24, 32) disappears into it; against a light background the head's and an MPFB2 body's silhouettes, the eye openings and the creases show as even 2-pixel lines with three toon bands.

## src/ribbon.rs, src/shaders/ribbons.wgsl · hair fibres as camera-facing strips
- refers-to: src/ribbon.rs :: Fibres, Fibres::from_groom, RibbonBuffers::strip, RibbonBuffers::fibres; src/scene.rs :: Strands::fibres, Strands::budget, Scene::add_fibres, set_fibres; src/render.rs :: GpuRibbons, ribbon_upload, sync, encode; src/shaders/ribbons.wgsl
- kind: decision
- logged: v0.14.0 · 2026-12-20

Spec 5.4: strands as camera-facing two-triangle strips per span with adaptive budgets. `Fibres` is flat (points per fibre, then per point position, radius and colour) and `from_groom` takes frg-groom's fibres from its head frame into the body's by `Head::origin`, the groom lane's join; `Strands` gains the fibres and a triangle budget, and old line strands draw as before. The strip is built once per change on the CPU (two vertices per point with the point's tangent, a side sign, the width and the colour) and turned to face the camera in the vertex shader, so orbiting costs no upload: the screen direction of the tangent gives the strip's perpendicular, and its half-width in pixels is the projected world radius, never under 0.6 pixel. Thin fibres would vanish or alias at that floor, so their alpha carries their coverage (radius over the floor, at least 0.5) and the pipeline uses alpha-to-coverage under multisampling, writing depth, so no sorting is needed. Over budget, every k-th fibre is kept (k the overshoot rounded up) and widened by the square root of k to keep about the same coverage, deterministic and even across the head. A negative width means pixels and unlit colour, which the toon outlines use. Lighting is Kajiya and Kay's tangent model (1989) for the three studio lights plus the sky term, tone mapped like the meshes. Rendered on llvmpipe and looked at: form3d-groom's `long_waves` on MPFB2 (13,200 fibres, 818,400 triangles) and `afro` on MHR (13,800 fibres) over skin-shaded bodies from the front and the back, and both again under a 60,000-triangle budget (thinner, the shape kept). About 8 s for the three frames on llvmpipe, building included.

## the rendering patent check
- refers-to: src/shaders/*.wgsl
- kind: decision
- logged: v0.14.0 · 2026-12-20

COMMON Round 3 asks for a patent check of rendering methods that might be claimed. Searched Google Patents on 20 December 2026 (EST), claims read through WebFetch; an engineering record, not legal clearance. Skin: Warner Bros. US 7,536,047 B2 (priority 2002, expired) and its continuation US 8,515,157 B2 (filed 2009 from the 2003 application, so its term ends with the parent's) claim rendering a diffuse light map, blurring it and combining it with a colour map; ours blurs nothing at render time: frg-look pre-integrates its own diffusion profile against a circle of each curvature into a lookup (Penner and Borshukov, "Pre-Integrated Skin Shading", GPU Pro 2, 2011, a published method), and the shader reads that lookup by normal-light angle and a curvature from screen derivatives. Eyes: Lucasfilm US 9,142,055 B1 (filed 2011, active) claims deforming the internal eye geometry so its vertices sit where refraction would show them; ours moves no vertex, it refracts the view ray per pixel at an analytic cornea and reads the iris texture where the ray meets a recessed plane (Snell's law and a ray-plane intersection, as in published parallax eye shading). Transfolio US 12,033,274 B2 (2021, active) computes an iris colour from melanin at refraction points; ours reads a texture. Hair strips: no claim found on drawing polylines as camera-facing strips widened in the vertex shader, a long-standing published practice; the lighting is Kajiya and Kay's 1989 model (expired). Studio lights: the area lights are a fixed grid of points on each light (plain quadrature) with a ray test against each flag; no claim found.

## src/look.rs, src/shaders/mesh.wgsl · skin, eye and toon shading previews
- refers-to: src/look.rs :: Shading, SkinShading, skin_vertices, EyeShading, ToonShading; src/scene.rs :: Object::shading, Scene::set_shading; src/render.rs :: look_rows, look_bind, image_view, sync; src/shaders/mesh.wgsl :: fs_mesh, skin_light, skin_delta, eye_uv
- kind: decision
- logged: v0.14.0 · 2026-12-20

The look lane's join (form3d-view: the toon pass, skin with `CurvatureLut` and the two lobes, textures). An object's `shading` picks the fragment path; the object uniform gains a mode and three rows of parameters, a third bind group carries two textures (a lookup and an image) with one linear clamping sampler, a 1 by 1 white pair for every other object, and a fifth vertex buffer carries per-vertex parameters. Bind groups are rebuilt only when the shading's image changes (keyed by the `Arc`), not on every pose. Skin: frg-look's curvature lookup baked once per look (64 by 32, curvature to 1.5 per mm), stored biased in 8 bits with its range; curvature per pixel is the length of the normal's screen derivative over the position's (the usual estimate in raster pre-integrated skin), in per millimetre; each light's diffuse is Lambert plus the looked-up delta, under the shared Fresnel of the two GGX lobes (broad and oil, the oil weighted by the look's oil weight plus the vertex's oil and wetness, and pulled smoother by wetness), fuzz a faint grazing term; the environment term as the standard path. `skin_vertices` does the per-vertex work on the CPU, once per shape: frg-look's regional modifiers at the app's anchors change the pigment (the gain is recomputed only where the pigment changed), makeup layers project through a face frame and composite, giving the albedo (as vertex colours) and oil, wetness, fuzz and shimmer. Eye: the eyeball is read in its own frame (centre at the object origin, looking along +Z), so any sphere works without texture coordinates; frg-look's eye texture uses the azimuthal equidistant front projection, which the shader inverts; inside the limbus a view ray refracts at the cornea (a sphere normal bulged forward by 0.08, index 1.376 from the look) and reads the iris where it meets a plane 0.1 radii behind the limbus, the cornea adds a sharp GGX highlight (roughness 0.04, F0 0.025), the sclera is rougher. Our constants. Toon: the key light's half-Lambert cut into `bands` flat steps between the shadow colour and the base colour, a rim term, no tone mapping, so flat colours stay flat. Rendered on llvmpipe and looked at: MHR's head with skin shading beside the standard look (softer terminator, the oil lobe on forehead and nose), three eyes with different looks front and from the side (the iris stays recessed behind the cornea at grazing view), frg-toon's head in three bands.

## src/scene.rs, src/render.rs · per-vertex colour and one viewport across scenes
- refers-to: src/scene.rs :: Object::colors, Scene::set_colors, Scene::uid, Default, Clone; src/render.rs :: GpuMesh::colors, upload_mesh, sync; src/shaders/mesh.wgsl :: vs_mesh, fs_mesh
- kind: fix
- logged: v0.14.0 · 2026-12-20

The mouth lane's notes (joins 5 and 6). Colour: frg-mouth's tooth, gum and tongue tints and its crown shadow are per-vertex values, and the viewport could only draw a flat material per object. `Object::colors` (linear RGBA, set by `Scene::set_colors`, checked against the vertex count) is a fourth vertex buffer multiplying the material's base colour; objects without it upload white, so every existing scene draws as before. `MeshData` and `Material` keep their fields: both are plain structs apps build with literals, so a new field would have broken them (law 7); `Object` cannot be built outside the crate, so it takes the new field. Cache: `Viewport` keeps GPU meshes and strands by object id and revision, and both restart at 1 in every new `Scene`, so one viewport drawing a second scene reused the first scene's buffers wherever ids and revisions matched. Every scene now has a process-unique identity (an atomic counter; a clone gets a new one, since its revisions diverge from the original's), and `sync` drops the cached meshes and strands when the scene it is given is not the one it last drew. Checked in scratch on llvmpipe: one viewport rendering a vertex-coloured sphere scene and then a cube scene whose object has the same id and revision draws the cube.
