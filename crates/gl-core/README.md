# gl-core

The OpenGL 1.1 implementation our installable client drivers share ([graphics design, 5.2](../../docs/designs/graphics.md#52-our-icds)). It knows no board and no
Windows: a `Gl` holds a context (matrix stacks, lighting, texture objects, the current vertex attributes, client arrays), turns `begin`/`vertex`/`end` and array
draws into window-space triangles, lines and points (transform, light, clip to the view volume, viewport), and draws them with a CPU rasteriser into an RGBA colour
buffer and a 24-bit depth buffer. A head's ICD keeps the context and ships the colour buffer to its screen, or, for a board that can paint but not be read back, a span stream of what the rasteriser wrote; a head with a rasteriser of its own
replaces `Gl::draw_tri`, `draw_line` and `draw_point` and keeps the rest.

- `math` has the float helpers `core` lacks (sine and cosine in degrees, square root, floor, matrix products), written with only `+ - * /` so a scene hashes the same on the host and in a guest.
- `raster` draws triangles by integer edge functions on 1/16-pixel vertices at pixel centres with the top-left rule, so quads that share an edge neither gap nor overlap and axis-aligned quads cover exactly the pixels OpenGL fixes. Fragments go through scissor, depth test, texture environment and blending.
- `span` records the columns each row of the colour buffer was written in and, at a flush (`Gl::hw_flush`, which a colour clear also does first), reads those pixels from the buffer as the ops a board draws: a flat rectangle (rows of one colour and extent merge) and a run of pixels (a flat stretch of eight pixels or more is cut out as a rectangle), top-left origin. A pixel drawn over twice goes out once, in its final colour. `Gl::hw_enable` turns it on; the ICD takes the stream with `hw_take` and sends it to its display driver. The colour buffer is kept whole either way, for `glReadPixels` and as the fallback.
- `slots` is the 336-entry dispatch table `opengl32` on NT 4.0 asks a driver for, in slot order, read from the stubs of the NT 4.0 MIPS `opengl32.dll` on the CD.
- `scene` is the fixed scene `glscene.exe` draws (two lit, depth-tested cubes, one textured, then an exact-coverage overlay), written once against an `Api` trait so the host tests and the guest program run the same calls.
- `icd` (feature `nt`) is the user-mode half of an ICD: the `Drv*` exports, the dispatch table, and the escapes that carry a frame to the display DLL. A head's DLL supplies `GL_HEAD` and an allocator.

**Implemented:** immediate mode (all of `glBegin` modes), the matrix stacks and `glFrustum`/`glOrtho`/rotate/translate/scale, one to eight positional or directional lights (no spot lights), material and colour material, flat and smooth shading, face culling, depth test and mask, scissor, blending, 2D textures (RGBA/RGB/luminance/alpha, nearest and bilinear on level 0, repeat and clamp, replace/modulate/decal), client vertex arrays, `glReadPixels`, `glGetIntegerv` for the common names.
**Not implemented** (each is `GL_INVALID_OPERATION`): display lists, evaluators, feedback and selection, accumulation and stencil, fog, clip planes, stipples, texture generation, bitmaps and `glDrawPixels`, mipmaps, polygon modes, polygon offset, `glPushAttrib`.

**Product.** None: this is OpenGL, not a chip. The head that uses it today is Newport (`drivers/newport-gl`).

**Sources.** The OpenGL 1.1 specification for every rule (coverage, lighting, texture environment, defaults); Microsoft's *OpenGL Installable Client Driver Reference Guide* for the ICD (established); the dispatch order from the shipped `opengl32.dll` (observed).

**Build and test.** The pipeline and rasteriser run on the host without kits:

```sh
tools/toolchain/ctr WORK sh /src/tools/toolchain/test-host.sh . -p gl-core
```

The span stream's host test replays the scene's stream onto a window and compares it with the colour buffer pixel for pixel.

`nt` builds only inside an ICD's `build.sh`, for the `mipsel-nt-user` target (hard-float: `opengl32` passes float arguments in FPU registers).
