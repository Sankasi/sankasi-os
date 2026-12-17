//! The GPU scene: the CPU-composed desktop as one texture, the overlay over its frosted backdrop, the cursor on top.
//! GLSL ES 1.00, so it runs on any GLES 2 driver. Frame coordinates are pixels with y down; frame row 0 is the first
//! row in memory of the display buffer (GL's window y 0), so nothing is flipped.

use anyhow::{anyhow, bail, Result};
use glow::HasContext;

use crate::state::Rect;

const VS: &str = r#"
attribute vec2 a_pos;
uniform vec4 u_rect;
uniform vec2 u_size;
varying vec2 v_px;
void main() {
    v_px = u_rect.xy + a_pos * u_rect.zw;
    gl_Position = vec4(v_px / u_size * 2.0 - 1.0, 0.0, 1.0);
}
"#;

/// The desktop, and over it the overlay: a client's premultiplied RGBA, frosted over the blurred backdrop where the material is
/// (glass::frost_weight: faint shadows stay clear, material bodies frost fully), as shell::blend_span does on the CPU.
const FS_COMPOSE: &str = r#"
precision highp float;
varying vec2 v_px;
uniform vec2 u_size;
uniform sampler2D u_base;
uniform sampler2D u_over;
uniform sampler2D u_blur;
uniform vec4 u_over_rect;
uniform vec4 u_blur_rect;
uniform float u_frost;
uniform float u_sat;
uniform float u_lift;
uniform vec4 u_adapt;
uniform float u_noise;      // the material's grain amplitude in backdrop levels / 255 (glass::backdrop_noise_amp)
uniform vec4 u_clamp;       // BL2253: the tint clamp: mix, then the tint colour (glass::TintClamp), 0 for none
vec3 edge_lin(vec3 c) { return mix(c / 12.92, pow((c + 0.055) / 1.055, vec3(2.4)), step(vec3(0.04045), c)); }
vec3 edge_enc(vec3 l) { l = clamp(l, 0.0, 1.0); return mix(l * 12.92, 1.055 * pow(l, vec3(1.0 / 2.4)) - 0.055, step(vec3(0.0031308), l)); }
float grain(vec2 p) {
    // glass::noise_unit: interleaved gradient noise, static, -1..1
    return 2.0 * fract(52.9829189 * fract(dot(floor(p), vec2(0.06711056, 0.00583715)))) - 1.0;
}
// BL15: night light colour adjustment applied on the GPU path for parity with CPU.
uniform vec3 u_gain;
uniform float u_brightness;
void main() {
    vec3 c = texture2D(u_base, v_px / u_size).rgb;
    vec2 ot = (v_px - u_over_rect.xy) / u_over_rect.zw;
    if (u_over_rect.z > 0.0 && ot.x >= 0.0 && ot.y >= 0.0 && ot.x < 1.0 && ot.y < 1.0) {
        vec4 o = texture2D(u_over, ot);
        vec3 under = c;
        vec2 bt = (v_px - u_blur_rect.xy) / u_blur_rect.zw;
        if (u_frost > 0.5 && bt.x >= 0.0 && bt.y >= 0.0 && bt.x < 1.0 && bt.y < 1.0) {
            float t = clamp((o.a * 255.0 - FROST_ALPHA_LOW) / (FROST_ALPHA_FULL - FROST_ALPHA_LOW), 0.0, 1.0);
            vec3 b = texture2D(u_blur, bt).rgb;
            float l = dot(b, vec3(0.2126, 0.7152, 0.0722));
            b = clamp(floor((vec3(l) + (b - vec3(l)) * u_sat) * 255.0 + 0.5) / 255.0, 0.0, 1.0);
            b = clamp(floor((b + (vec3(1.0) - b) * u_lift) * 255.0 + 0.5) / 255.0, 0.0, 1.0);
            if (u_adapt.x > 0.5) {
                // glass::adapt_gain per pixel of the blurred backdrop, rounded to a byte
                float lu = dot(b * 255.0, vec3(0.2126, 0.7152, 0.0722));
                float g = 1.0;
                float off = 0.0;
                if (u_adapt.x < 1.5) {
                    if (lu > u_adapt.y) {
                        g = 1.0 + (u_adapt.y / lu - 1.0) * u_adapt.w;
                    }
                } else if (lu < u_adapt.z) {
                    g = 1.0 + ((255.0 - u_adapt.z) / max(255.0 - lu, 1.0) - 1.0) * u_adapt.w;
                    off = 255.0 * (1.0 - g);
                }
                b = clamp(floor(b * 255.0 * g + off + 0.5) / 255.0, 0.0, 1.0);
            }
            b = clamp(floor((mix(b, u_clamp.gba, u_clamp.r)) * 255.0 + 0.5) / 255.0, 0.0, 1.0);
            b = clamp(floor((b + vec3(grain(v_px - u_blur_rect.xy) * u_noise)) * 255.0 + 0.5) / 255.0, 0.0, 1.0);
            under = mix(c, b, t * t * (3.0 - 2.0 * t));
        }
        c = o.rgb + under * (1.0 - o.a);   // a client's buffer: premultiplied (wl_shm ARGB8888)
    }
    // BL15: apply night light gain and brightness in linear space (sRGB FBO handles decode/encode).
    c *= u_gain * u_brightness;
    gl_FragColor = vec4(c, 1.0);
}
"#;

/// A premultiplied RGBA image (the cursor), blended with ONE, ONE_MINUS_SRC_ALPHA.
const FS_IMAGE: &str = r#"
precision highp float;
varying vec2 v_px;
uniform sampler2D u_img;
uniform vec4 u_img_rect;
// D09: a window in motion is its snapshot drawn at a fraction of its opacity: `u_fade` 0 draws the image as it is (the
// default of an unset uniform, so every other draw is unchanged), 1 draws `u_neutral` (0 for a premultiplied over)
uniform float u_fade;
uniform float u_neutral;
void main() {
    vec4 c = texture2D(u_img, (v_px - u_img_rect.xy) / u_img_rect.zw);
    gl_FragColor = c + (vec4(u_neutral) - c) * u_fade;
}
"#;

/// BL2113: a window snapshot drawn smaller than it is: each output pixel is the exact mean of the texels it covers (a box / area
/// filter, the software `shell::switcher::area_reduce`), up to 16 texels each way (a reduction of up to 15x). Weights are the overlap
/// of the pixel's footprint with each texel, so a fractional step is exact; premultiplied in, premultiplied out.
const FS_AREA: &str = r#"
precision highp float;
varying vec2 v_px;
uniform sampler2D u_img;
uniform vec4 u_img_rect;
uniform vec2 u_tex;
uniform float u_fade;
uniform float u_neutral;
void main() {
    vec2 stp = u_tex / u_img_rect.zw;
    vec2 p0 = (v_px - 0.5 - u_img_rect.xy) * stp;
    vec2 p1 = p0 + stp;
    vec2 first = floor(p0);
    vec4 acc = vec4(0.0);
    float tot = 0.0;
    for (int j = 0; j < 16; j++) {
        float ty = first.y + float(j);
        float wy = min(p1.y, ty + 1.0) - max(p0.y, ty);
        if (wy > 0.0) {
            for (int i = 0; i < 16; i++) {
                float tx = first.x + float(i);
                float wx = min(p1.x, tx + 1.0) - max(p0.x, tx);
                if (wx > 0.0 && tx >= 0.0 && ty >= 0.0 && tx < u_tex.x && ty < u_tex.y) {
                    acc += texture2D(u_img, (vec2(tx, ty) + 0.5) / u_tex) * (wx * wy);
                    tot += wx * wy;
                }
            }
        }
    }
    vec4 c = acc / max(tot, 0.000001);
    gl_FragColor = c + (vec4(u_neutral) - c) * u_fade;
}
"#;

/// The largest reduction the area shader takes (its 16 taps each way, with one for a fractional start).
pub const AREA_MAX_REDUCTION: f32 = 15.0;
/// Below this reduction the plain bilinear draw is as good as an area filter.
pub const AREA_MIN_REDUCTION: f32 = 1.25;

/// A window's client buffer in one of its rounded corners: premultiplied (as clients send it), cut to a circle of radius `u_r` tangent to
/// the rect `u_clip`'s sides. Only the corners' squares use it: the rest of the buffer goes through the plain image
/// program, so a large window costs nothing more.
const FS_ROUNDED: &str = r#"
precision highp float;
varying vec2 v_px;
uniform sampler2D u_img;
uniform vec4 u_img_rect;
uniform vec4 u_clip;
uniform float u_r;
uniform float u_opacity;
void main() {
    vec4 c = texture2D(u_img, (v_px - u_img_rect.xy) / u_img_rect.zw);
    vec2 half_ = u_clip.zw * 0.5;
    vec2 q = abs(v_px - u_clip.xy - half_) - (half_ - vec2(u_r));
    float d = corner_norm(max(q, vec2(0.0)), u_r) - u_r;
    gl_FragColor = c * clamp(0.5 - d, 0.0, 1.0) * u_opacity;
}
"#;

/// CG4: the frosted backdrop on the GPU, as glass::blurred_region on the CPU: the region at half size (each pixel
/// the mean of a 2 x 2 block), then three box blurs across and down, edges clamped.
const FS_DOWN: &str = r#"
precision highp float;
varying vec2 v_px;
uniform sampler2D u_src;
uniform vec2 u_src_size;
uniform vec4 u_region;
// BL4418: the side of the averaged block: 2 (half resolution, every glass) or 4 (quarter, the window acrylic's wide blur)
uniform float u_factor;
vec3 at(vec2 p) {
    p = clamp(p, u_region.xy, u_region.xy + u_region.zw - 1.0);
    return texture2D(u_src, (p + 0.5) / u_src_size).rgb;
}
void main() {
    vec2 p = u_region.xy + floor(v_px) * u_factor;
    vec3 c = vec3(0.0);
    for (int j = 0; j < 4; j++) {
        for (int i = 0; i < 4; i++) {
            if (float(i) < u_factor && float(j) < u_factor) {
                c += at(p + vec2(float(i), float(j)));
            }
        }
    }
    gl_FragColor = vec4(c / (u_factor * u_factor), 1.0);
}
"#;

const FS_BOX: &str = r#"
precision highp float;
varying vec2 v_px;
uniform sampler2D u_src;
uniform vec2 u_src_size;
uniform vec2 u_dir;
uniform float u_rad;
void main() {
    vec3 s = vec3(0.0);
    for (int i = -64; i <= 64; i++) {
        // whole taps for |i| <= floor(u_rad), the fraction of the next tap on each side (the box is 2 u_rad + 1 wide, as glass::box_pass)
        float wgt = clamp(u_rad + 1.0 - abs(float(i)), 0.0, 1.0);
        if (wgt <= 0.0) {
            continue;
        }
        s += wgt * texture2D(u_src, (v_px + u_dir * float(i)) / u_src_size).rgb;
    }
    gl_FragColor = vec4(s / (2.0 * u_rad + 1.0), 1.0);
}
"#;

/// D09: a window's shadow as a factor, drawn with `Blend::Mul` (out = under * factor): the same function as
/// `windows::motion::build_shadow_mask` and `draw_shadow` on the CPU, evaluated per pixel, so a resize or a focus change
/// makes no image at all. Per layer a Gaussian-blurred span in x and in y (the erf of Abramowitz-Stegun 7.1.26, as the CPU),
/// the layers combined as `1 - prod(1 - row * col)`, the alpha rounded to a byte as the CPU's mask is, then the tint. Where the
/// window itself is (all but outside its rounded corners) nothing is drawn.
const FS_SHADOW: &str = r#"
precision highp float;
varying vec2 v_px;
uniform vec4 u_frame;      // the window's box (frame pixels): x, y, w, h
uniform float u_rad;       // its corner radius (frame pixels)
uniform vec3 u_tint;       // the shadow tint, 0..1
uniform float u_str;       // the shadow's strength 0..1 (a focus change eases between two shadows: each at its weight)
uniform float u_n;         // layers (at most 4)
uniform vec3 u_lay[4];     // per layer: y offset (frame pixels), sigma (frame pixels), alpha

float erf_(float x) {
    float sg = x < 0.0 ? -1.0 : 1.0;
    float a = abs(x);
    float t = 1.0 / (1.0 + 0.3275911 * a);
    float y = 1.0 - (((((1.061405429 * t - 1.453152027) * t) + 1.421413741) * t - 0.284496736) * t + 0.254829592) * t * exp(-a * a);
    return sg * y;
}
float cover(float p, float a, float b, float sigma) {
    if (sigma < 0.01) {
        return (p >= a && p < b) ? 1.0 : 0.0;
    }
    float k = 1.41421356 * sigma;
    return 0.5 * (erf_((p - a) / k) - erf_((p - b) / k));
}

// BL5612: the layer's shadow of the plain rectangle minus the blur of the four missing corner pieces (what the corners' rounding
// takes away), as the CPU's `build_shadow_mask` does: without it the cut-out corner boxes keep the rectangle's full shadow, a dark
// rectangular halo outside the arc. The missing piece of each corner is summed row by row: per row a span 0..xa of the corner.
float corner_missing(vec2 p, float oy, float sigma) {
    float w = u_frame.z;
    float h = u_frame.w;
    float R = min(u_rad, 0.5 * min(w, h));
    if (R < 0.5) {
        return 0.0;
    }
    float reach = R + 4.5 * sigma + 2.0;
    float tot = 0.0;
    for (int c = 0; c < 4; c++) {
        float fx = (c == 1 || c == 3) ? -1.0 : 1.0;
        float fy = (c >= 2) ? -1.0 : 1.0;
        vec2 q = vec2(fx > 0.0 ? p.x : w - p.x, fy > 0.0 ? p.y - oy : h + oy - p.y);
        if (q.x < -reach || q.x > reach || q.y < -reach || q.y > reach) {
            continue;
        }
        for (int j = 0; j < 64; j++) {
            if (float(j) >= R) {
                break;
            }
            float dy = R - float(j) - 0.5;
            float xa = R - sqrt(max(R * R - dy * dy, 0.0));
            tot += cover(q.x, 0.0, xa, sigma) * cover(q.y, float(j), float(j) + 1.0, sigma);
        }
    }
    return tot;
}
void main() {
    vec2 p = v_px - u_frame.xy;
    vec2 ip = floor(p);
    if (ip.x >= 0.0 && ip.x < u_frame.z && ip.y >= 0.0 && ip.y < u_frame.w) {
        vec2 q = vec2(min(ip.x, u_frame.z - 1.0 - ip.x), min(ip.y, u_frame.w - 1.0 - ip.y));
        vec2 d = vec2(u_rad) - q - 0.5;
        float cov = 1.0;
        if (d.x > 0.0 && d.y > 0.0) {
            // BL9946: a pill's ends are half circles, as in the CPU's build_shadow_mask
            cov = clamp(u_rad - (u_rad * 2.0 >= min(u_frame.z, u_frame.w) ? length(d) : corner_norm(d, u_rad)) + 0.5, 0.0, 1.0);
        }
        if (cov >= 0.5) {
            discard;
        }
    }
    float keep = 1.0;
    for (int l = 0; l < 4; l++) {
        if (float(l) >= u_n) {
            break;
        }
        vec3 L = u_lay[l];
        float col = cover(p.x, 0.0, u_frame.z, L.y);
        float row = L.z * cover(p.y, L.x, u_frame.w + L.x, L.y);
        float v = max(row * col - L.z * corner_missing(p, L.x, L.y), 0.0);
        keep *= 1.0 - v;
    }
    float a = floor((1.0 - keep) * 255.0 + 0.5) / 255.0 * u_str;
    gl_FragColor = vec4(1.0 - a + a * u_tint, 1.0);
}
"#;

/// D09 (owner PC, Vega 8 at its idle clock: the shadow's per-pixel erf cost 6 of a 17.7 ms whole frame at 4K): the same shadow
/// factor read from per-layer column and row profiles (separable, computed once per window size and theme on the CPU by
/// `windows::motion::coverage`, as the CPU's own mask is): four texture reads of 16-bit values (high and low byte in two rows)
/// per pixel and four multiplies instead of 16 erf. Row 0/1: the columns' high/low bytes, row 2/3: the rows' (alpha folded in),
/// the four layers in R, G, B, A.
// The 16-bit value is (high * 256 + low) / 65535 with both bytes read as 0..1: that is high * (255 / 256) + low * (1 / 257). It is
// written as two multiplies, not as `(high * 256.0 + low) * (255.0 / 65535.0)`: Mesa's GLSL optimiser (llvmpipe, 25.0) dropped the
// whole shader tail after that form (no uniform but the vertex ones stayed active), so the profile shadow drew nothing.
const FS_SHADOW_PROF: &str = r#"
precision highp float;
varying vec2 v_px;
uniform vec4 u_frame;      // the window's box (frame pixels): x, y, w, h
uniform float u_rad;       // its corner radius (frame pixels)
uniform vec3 u_tint;       // the shadow tint, 0..1
uniform float u_str;       // the shadow's strength 0..1 (a focus change eases between two shadows: each at its weight)
uniform sampler2D u_prof;
uniform vec4 u_dom;        // the shadow's extent relative to the frame: x0, y0, width, height
uniform float u_pw;        // the profile texture's width
uniform float u_R;         // the texture covers positions -R .. R relative to an edge (BL1984)
uniform float u_n;         // the number of layers
uniform vec3 u_lay[4];     // per layer: y offset, sigma, alpha
// BL1984: the profile is the EDGE term of each layer, E(u) = 0.5 + 0.5 erf(u / (sqrt 2 sigma)), the Gaussian-blurred half plane, as
// 16-bit values (high and low byte in two rows, the four layers in R, G, B, A). It does not depend on the window's size: the
// coverage of a span 0..w is E(x) - E(x - w), two reads, so the one texture serves every frame size of its size class.
// The 16-bit value is (high * 256 + low) / 65535 with both bytes read as 0..1: that is high * (255 / 256) + low * (1 / 257). It is
// written as two multiplies, not as `(high * 256.0 + low) * (255.0 / 65535.0)`: Mesa's GLSL optimiser (llvmpipe, 25.0) dropped the
// whole shader tail after that form (no uniform but the vertex ones stayed active), so the profile shadow drew nothing.
float erf_(float x) {
    float sg = x < 0.0 ? -1.0 : 1.0;
    float a = abs(x);
    float t = 1.0 / (1.0 + 0.3275911 * a);
    float y = 1.0 - (((((1.061405429 * t - 1.453152027) * t) + 1.421413741) * t - 0.284496736) * t + 0.254829592) * t * exp(-a * a);
    return sg * y;
}
float cover(float p, float a, float b, float sigma) {
    if (sigma < 0.01) {
        return (p >= a && p < b) ? 1.0 : 0.0;
    }
    float k = 1.41421356 * sigma;
    return 0.5 * (erf_((p - a) / k) - erf_((p - b) / k));
}

// BL5612: the layer's shadow of the plain rectangle minus the blur of the four missing corner pieces (what the corners' rounding
// takes away), as the CPU's `build_shadow_mask` does: without it the cut-out corner boxes keep the rectangle's full shadow, a dark
// rectangular halo outside the arc. The missing piece of each corner is summed row by row: per row a span 0..xa of the corner.
float corner_missing(vec2 p, float oy, float sigma) {
    float w = u_frame.z;
    float h = u_frame.w;
    float R = min(u_rad, 0.5 * min(w, h));
    if (R < 0.5) {
        return 0.0;
    }
    float reach = R + 4.5 * sigma + 2.0;
    float tot = 0.0;
    for (int c = 0; c < 4; c++) {
        float fx = (c == 1 || c == 3) ? -1.0 : 1.0;
        float fy = (c >= 2) ? -1.0 : 1.0;
        vec2 q = vec2(fx > 0.0 ? p.x : w - p.x, fy > 0.0 ? p.y - oy : h + oy - p.y);
        if (q.x < -reach || q.x > reach || q.y < -reach || q.y > reach) {
            continue;
        }
        for (int j = 0; j < 64; j++) {
            if (float(j) >= R) {
                break;
            }
            float dy = R - float(j) - 0.5;
            float xa = R - sqrt(max(R * R - dy * dy, 0.0));
            tot += cover(q.x, 0.0, xa, sigma) * cover(q.y, float(j), float(j) + 1.0, sigma);
        }
    }
    return tot;
}
float edge_term(float u, int l) {
    float ux = (u + u_R) / u_pw;
    vec4 v = texture2D(u_prof, vec2(ux, 0.25)) * 0.99609375 + texture2D(u_prof, vec2(ux, 0.75)) * 0.00389105058;
    if (l == 0) { return v.x; }
    if (l == 1) { return v.y; }
    if (l == 2) { return v.z; }
    return v.w;
}
void main() {
    vec2 p = v_px - u_frame.xy;
    vec2 ip = floor(p);
    if (ip.x >= 0.0 && ip.x < u_frame.z && ip.y >= 0.0 && ip.y < u_frame.w) {
        vec2 q = vec2(min(ip.x, u_frame.z - 1.0 - ip.x), min(ip.y, u_frame.w - 1.0 - ip.y));
        vec2 d = vec2(u_rad) - q - 0.5;
        float cov = 1.0;
        if (d.x > 0.0 && d.y > 0.0) {
            // BL9946: a pill's ends are half circles, as in the CPU's build_shadow_mask
            cov = clamp(u_rad - (u_rad * 2.0 >= min(u_frame.z, u_frame.w) ? length(d) : corner_norm(d, u_rad)) + 0.5, 0.0, 1.0);
        }
        if (cov >= 0.5) {
            discard;
        }
    }
    float keep = 1.0;
    vec2 d = ip - u_dom.xy;
    if (d.x >= 0.0 && d.y >= 0.0 && d.x < u_dom.z && d.y < u_dom.w) {
        float px = d.x + u_dom.x + 0.5;
        float py = d.y + u_dom.y + 0.5;
        for (int l = 0; l < 4; l++) {
            if (float(l) < u_n) {
                float c = edge_term(px, l) - edge_term(px - u_frame.z, l);
                float r = u_lay[l].z * (edge_term(py - u_lay[l].x, l) - edge_term(py - u_frame.w - u_lay[l].x, l));
                float v = max(r * c - u_lay[l].z * corner_missing(vec2(px, py), u_lay[l].x, u_lay[l].y), 0.0);
                keep *= 1.0 - v;
            }
        }
    }
    float a = floor((1.0 - keep) * 255.0 + 0.5) / 255.0 * u_str;
    gl_FragColor = vec4(1.0 - a + a * u_tint, 1.0);
}
"#;

/// A layer client frosted over the blur of the frame under it, drawn with ONE, ONE_MINUS_SRC_ALPHA into the frame:
/// out = o + (under * (1 - f) + blur * f) * (1 - a), o premultiplied (a client's buffer), as shell::blend_span on the
/// CPU (f: glass::frost_weight).
const FS_GLASS: &str = r#"
precision highp float;
varying vec2 v_px;
uniform sampler2D u_img;
uniform sampler2D u_blur;
uniform vec4 u_rect;
uniform vec4 u_blur_rect;
uniform float u_sat;       // the blurred backdrop's saturation (glass::BAR_SATURATION for the bar material, 1 otherwise)
uniform vec2 u_corner;     // the rect's top and bottom corner radii (pixels): a rounded window's client is cut to them
uniform float u_lift;      // glass::BAR_FROST_LIFT for the bar material (0 otherwise)
uniform vec4 u_adapt;      // the bar material's adaptation: mode (0 none, 1 dark theme, 2 light theme), cap, floor, strength (glass::ADAPT_*)
uniform float u_noise;     // the material's grain amplitude in backdrop levels / 255 (glass::backdrop_noise_amp)
uniform vec4 u_clamp;      // BL2253: the tint clamp: mix, then the tint colour (glass::TintClamp), 0 for none
uniform float u_dlift;     // BL4082: the dark-elevation surface lift: linear-light amount added to the covered surface after the tint and the ink (0 for none)
uniform float u_force;     // BL5151: 1.0 for force_frost surfaces (launcher, Control Centre, top bar) — backdrop -> frost -> client pixels so opaque content stays visible but window text behind is never readable
uniform float u_rim;       // BL9367: the 1 px inner rim highlight alpha (material.bar rim_light token), 0 for none
vec3 edge_lin(vec3 c) { return mix(c / 12.92, pow((c + 0.055) / 1.055, vec3(2.4)), step(vec3(0.04045), c)); }
vec3 edge_enc(vec3 l) { l = clamp(l, 0.0, 1.0); return mix(l * 12.92, 1.055 * pow(l, vec3(1.0 / 2.4)) - 0.055, step(vec3(0.0031308), l)); }
float grain(vec2 p) {
    // glass::noise_unit: interleaved gradient noise, static, -1..1
    return 2.0 * fract(52.9829189 * fract(dot(floor(p), vec2(0.06711056, 0.00583715)))) - 1.0;
}
void main() {
    vec4 o = texture2D(u_img, (v_px - u_rect.xy) / u_rect.zw);
    vec2 bt = (v_px - u_blur_rect.xy) / u_blur_rect.zw;
    float f = 0.0;
    vec3 b = vec3(0.0);
    if (bt.x >= 0.0 && bt.y >= 0.0 && bt.x < 1.0 && bt.y < 1.0) {
        float t = clamp((o.a * 255.0 - FROST_ALPHA_LOW) / (FROST_ALPHA_FULL - FROST_ALPHA_LOW), 0.0, 1.0);
        f = t * t * (3.0 - 2.0 * t);
        b = texture2D(u_blur, bt).rgb;
        // glass::saturate on the CPU: around the Rec. 709 luma, rounded to a byte
        float l = dot(b, vec3(0.2126, 0.7152, 0.0722));
        b = clamp(floor((vec3(l) + (b - vec3(l)) * u_sat) * 255.0 + 0.5) / 255.0, 0.0, 1.0);
        b = clamp(floor((b + (vec3(1.0) - b) * u_lift) * 255.0 + 0.5) / 255.0, 0.0, 1.0);
        if (u_adapt.x > 0.5) {
            // glass::adapt_gain per pixel of the blurred backdrop, rounded to a byte
            float lu = dot(b * 255.0, vec3(0.2126, 0.7152, 0.0722));
            float g = 1.0;
            float off = 0.0;
            if (u_adapt.x < 1.5) {
                if (lu > u_adapt.y) {
                    g = 1.0 + (u_adapt.y / lu - 1.0) * u_adapt.w;
                }
            } else if (lu < u_adapt.z) {
                g = 1.0 + ((255.0 - u_adapt.z) / max(255.0 - lu, 1.0) - 1.0) * u_adapt.w;
                off = 255.0 * (1.0 - g);
            }
            b = clamp(floor(b * 255.0 * g + off + 0.5) / 255.0, 0.0, 1.0);
        }
        b = clamp(floor((mix(b, u_clamp.gba, u_clamp.r)) * 255.0 + 0.5) / 255.0, 0.0, 1.0);
        b = clamp(floor((b + vec3(grain(v_px - u_blur_rect.xy) * u_noise)) * 255.0 + 0.5) / 255.0, 0.0, 1.0);
    }
    // a window's rounded corners (as FS_ROUNDED): 1 where there are none
    vec2 hs = u_rect.zw * 0.5;
    vec2 pc = v_px - u_rect.xy - hs;
    float cr = pc.y < 0.0 ? u_corner.x : u_corner.y;
    float cov = 1.0;
    if (cr > 0.0) {
        vec2 q = abs(pc) - (hs - vec2(cr));
        cov = clamp(0.5 - (corner_norm(max(q, vec2(0.0)), cr) - cr), 0.0, 1.0);
    }
// BL5151/BL5460: force_frost surfaces (launcher, top bar, Control Centre) must show
    // the blurred backdrop BEHIND their content so window text behind them is never readable,
    // but the surface's OWN client pixels (icons, clock, labels) must remain visible on top.
    // Compositing order: backdrop -> frost tint -> client pixels.
    // For non-forced surfaces the original alpha-weighted blend is preserved.
    // For forced surfaces: the base colour is the blurred backdrop (not the live scene),
    // then the client is composited over it using its own alpha.
    // BL5590: a forced surface frosts wherever its client has coverage (any alpha), NOT over the transparent corners of its rounded
    // shape: frost_a = 1 everywhere made every launcher, popover and menu a dark SQUARE under its rounded container (the review's
    // "rectangular backing remains visible around the rounded container"). The frosted base is weighted by that coverage so the
    // premultiplied result stays valid.
    float cov_a = clamp(o.a * 255.0 / 6.0, 0.0, 1.0);
    float frost_a = mix(f, cov_a, u_force);
    vec3 frosted = b * frost_a;                        // the blurred backdrop, weighted by the frost coverage
    // BL5583: `o` is a PREMULTIPLIED client pixel (rgb already carries its alpha), so it goes over the frosted base as
    // o.rgb + frosted * (1 - o.a). `mix(frosted, o.rgb, o.a)` weighted the client colour by its alpha a second time: a tint
    // of alpha 0.32 contributed 0.32 x 0.32 of its colour, so the GPU top bar, launcher and Control Centre came out about
    // 3 levels darker than the CPU frame (and the tint read 0.23 against the table's 0.32 over a structured backdrop).
    vec3 rgb = o.rgb + frosted * (1.0 - o.a);          // client pixels (premultiplied) on top of frosted base
    float oa = 1.0 - (1.0 - o.a) * (1.0 - frost_a);
    if (u_dlift > 0.0 && o.a >= 0.5 && oa > 0.0) {
        // glass::add_surface_lift: the covered surface, after the tint and the ink
        vec3 un = clamp(rgb / oa, 0.0, 1.0);
        rgb = clamp(floor(edge_enc(edge_lin(un) + vec3(u_dlift)) * 255.0 + 0.5) / 255.0, 0.0, 1.0) * oa;
    }
    // BL9367 (astra49/desktop-bar-rim): 1 px inner rim highlight for glass surfaces that
    // carry a rim_light token (the top bar's material.bar). The rim is white at u_rim alpha,
    // strongest at the perimeter and fading 1.5 px inward, matching liquid-glass.md.
    if (u_rim > 0.0 && cov > 0.0) {
        float sd = max(max(-pc.x - hs.x, pc.x + hs.x - u_rect.z), max(-pc.y - hs.y, pc.y + hs.y - u_rect.w));
        if (cr > 0.0) {
            vec2 q = abs(pc) - (hs - vec2(cr));
            float d = corner_norm(max(q, vec2(0.0)), cr) - cr;
            sd = max(sd, d);
        }
        float inside = clamp(0.5 - sd, 0.0, 1.0);
        float band = inside * clamp(sd + 1.5, 0.0, 1.0);
        // BL5286 (loop #41: "the faint rectangular perimeter outside the rounded panel should disappear"): a layer surface reaches
        // this pass with no corner radius (u_corner 0), so the band ran round the buffer's RECTANGLE and was added over the clear
        // corners outside the client's rounded panel. The rim lives only where the client has coverage (cov_a, as the forced frost).
        float ra = band * u_rim * cov * cov_a;
        rgb = rgb + vec3(ra) * (1.0 - oa);
        oa = oa + ra * (1.0 - oa);
    }
    gl_FragColor = vec4(rgb, oa) * cov;
}
"#;

/// Vibrancy: the material of a window's frosted region on the GPU, as `glass::draw_vibrancy` on the CPU: the blurred backdrop
/// saturated around its Rec. 709 luma, laid under the tint at `u_alpha`, a 1 px top highlight along the region's top edge, opaque, and cut to
/// the window's rounded corners (`u_win` its client rect, `u_corner` its top and bottom radii). Drawn with ONE, ONE_MINUS_SRC_ALPHA.
const FS_VIB: &str = r#"
precision highp float;
varying vec2 v_px;
uniform sampler2D u_blur;
uniform vec4 u_rect;       // the region (frame pixels)
uniform vec4 u_blur_rect;  // where the blurred image lies (frame pixels)
uniform float u_sat;
uniform vec3 u_tint;       // 0..1
uniform float u_alpha;
uniform float u_hi;        // the top highlight's alpha
uniform float u_hi_h;      // and its height (frame pixels)
uniform vec4 u_win;        // the window's client rect (frame pixels)
uniform vec2 u_corner;     // its top and bottom corner radii
uniform float u_w;         // how much of it goes over the frame (1: all)
uniform sampler2D u_k;     // a frosted title bar: its factor image K (255 - alpha), read in place of u_w
uniform vec4 u_k_rect;     // where K lies (frame pixels)
uniform float u_k_alpha;   // full material alpha: normalize K into shape coverage
uniform float u_vlift;     // the sidebar material's lift toward white (0 for a title bar's plain blurred backdrop)
uniform vec4 u_vadapt;     // its adaptation: mode (0 none, 1 dark theme, 2 light theme), cap, floor, strength
uniform float u_use_k;     // 1 when K gives the weight (the CPU's frost_under weighs the blur by the bar's own alpha, pixel by pixel)
uniform float u_vnoise;    // a title bar's grain amplitude in backdrop levels / 255 (glass::backdrop_noise_amp), 0 for none
float vgrain(vec2 p) {
    // glass::noise_unit: interleaved gradient noise, static, -1..1
    return 2.0 * fract(52.9829189 * fract(dot(floor(p), vec2(0.06711056, 0.00583715)))) - 1.0;
}
void main() {
    vec2 bt = (v_px - u_blur_rect.xy) / u_blur_rect.zw;
    vec3 b = texture2D(u_blur, bt).rgb;
    float l = dot(b, vec3(0.2126, 0.7152, 0.0722));
    b = clamp(floor((vec3(l) + (b - vec3(l)) * u_sat) * 255.0 + 0.5) / 255.0, 0.0, 1.0);
    if (u_vlift > 0.0) {
        b = clamp(floor((b + (vec3(1.0) - b) * u_vlift) * 255.0 + 0.5) / 255.0, 0.0, 1.0);
    }
    if (u_vadapt.x > 0.5) {
        // glass::adapt_gain_with per pixel of the blurred backdrop, rounded to a byte
        float lu = dot(b * 255.0, vec3(0.2126, 0.7152, 0.0722));
        float g = 1.0;
        float off = 0.0;
        if (u_vadapt.x < 1.5) {
            if (lu > u_vadapt.y) {
                g = 1.0 + (u_vadapt.y / lu - 1.0) * u_vadapt.w;
            }
        } else if (lu < u_vadapt.z) {
            g = 1.0 + ((255.0 - u_vadapt.z) / max(255.0 - lu, 1.0) - 1.0) * u_vadapt.w;
            off = 255.0 * (1.0 - g);
        }
        b = clamp(floor(b * 255.0 * g + off + 0.5) / 255.0, 0.0, 1.0);
    }
    if (u_vnoise > 0.0) {
        b = clamp(floor((b + vec3(vgrain(v_px - u_blur_rect.xy) * u_vnoise)) * 255.0 + 0.5) / 255.0, 0.0, 1.0);
    }
    vec3 c = b * (1.0 - u_alpha) + u_tint * u_alpha;
    if (v_px.y - u_rect.y < u_hi_h) {
        c = c * (1.0 - u_hi) + vec3(u_hi);
    }
    vec2 hs = u_win.zw * 0.5;
    vec2 pc = v_px - u_win.xy - hs;
    float cr = pc.y < 0.0 ? u_corner.x : u_corner.y;
    float cov = 1.0;
    if (cr > 0.0) {
        vec2 q = abs(pc) - (hs - vec2(cr));
        cov = clamp(0.5 - (corner_norm(max(q, vec2(0.0)), cr) - cr), 0.0, 1.0);
    }
    float w = u_w;
    if (u_use_k > 0.5) {
        w = clamp((1.0 - texture2D(u_k, (v_px - u_k_rect.xy) / u_k_rect.zw).r) / max(u_k_alpha, 0.0001), 0.0, 1.0);
    }
    gl_FragColor = vec4(c, 1.0) * (cov * w);
}
"#;

/// BL4411: the window acrylic (docs/design/window-acrylic/spec.md, window_acrylic.rs `shade_f`): the blur of what lies behind the window
/// (`u_blur`, the desktop and the windows under it, half size, over `u_brect`) saturated, mixed with the tint, lifted, clouded (`u_cloud`, the seed-23 field),
/// hue-pulled and luminance-capped (Azure) or floored (Daylight), grained, and cut to the window's rounded corners; mode 1 draws
/// only the 1 px rim. Drawn with ONE, ONE_MINUS_SRC_ALPHA.
const FS_ACRYLIC: &str = r#"
precision highp float;
varying vec2 v_px;
uniform sampler2D u_blur;
uniform sampler2D u_cloud;
uniform vec2 u_screen;
uniform vec4 u_brect;      // where the blurred backdrop lies (frame pixels)
uniform vec4 u_win;        // the window's rect (frame pixels)
uniform vec2 u_corner;     // its top and bottom corner radii
uniform vec4 u_a;          // saturation, wallpaper share, lift, cloud gain
uniform vec4 u_b;          // hue pull, luminance cap, luminance floor, grain amplitude (levels / 255)
uniform vec3 u_tint;
uniform vec3 u_solid;      // the opaque fallback colour
uniform vec2 u_mix;        // mix toward solid (inactive window, 1 for Reduce transparency), rim alpha
uniform vec4 u_c;          // top light catch: alpha, height; inner band: alpha, width (frame pixels)
uniform float u_mode;      // 0 material, 1 rim
float alin(float c) { return c <= 0.04045 ? c / 12.92 : pow((c + 0.055) / 1.055, 2.4); }
float aenc(float c) { c = clamp(c, 0.0, 1.0); return c <= 0.0031308 ? c * 12.92 : 1.055 * pow(c, 1.0 / 2.4) - 0.055; }
float alum(vec3 c) { return 0.2126 * alin(c.r) + 0.7152 * alin(c.g) + 0.0722 * alin(c.b); }
float grain(vec2 p) {
    return 2.0 * fract(52.9829189 * fract(dot(floor(p), vec2(0.06711056, 0.00583715)))) - 1.0;
}
void main() {
    // BL4429: the corner a pixel is in is chosen by its distance from the top and the bottom edge (not by which half of the pane it is in):
    // a title-bar-only pane is shorter than twice its top radius, and its top corners reach below its middle (window_acrylic::signed_distance)
    vec2 lp = v_px - u_win.xy;
    float sd = max(max(-lp.x, lp.x - u_win.z), max(-lp.y, lp.y - u_win.w));
    float cr = 0.0;
    float dy = 0.0;
    if (u_corner.x > 0.0 && lp.y < u_corner.x) { cr = u_corner.x; dy = cr - lp.y; }
    else if (u_corner.y > 0.0 && u_win.w - lp.y < u_corner.y) { cr = u_corner.y; dy = cr - (u_win.w - lp.y); }
    float dx = max(cr - lp.x, lp.x - (u_win.z - cr));
    if (cr > 0.0 && dx > 0.0 && dy > 0.0) { sd = corner_norm(vec2(dx, dy), cr) - cr; }
    if (u_mode > 0.5) {
        float inside = clamp(0.5 - sd, 0.0, 1.0);
        float depth = -sd;
        float rim = inside * clamp(sd + 1.5, 0.0, 1.0) * u_mix.y;
        float top = max(v_px.y - u_win.y, 0.0);
        float cfade = clamp(min(v_px.x - u_win.x, u_win.x + u_win.z - v_px.x) / max(u_corner.x, 1.0), 0.0, 1.0);
        float catchv = u_c.y > 0.0 ? u_c.x * pow(clamp(1.0 - top / u_c.y, 0.0, 1.0), 2.0) * cfade * inside : 0.0;
        float inner = u_c.w > 0.0 ? u_c.z * pow(clamp(1.0 - depth / u_c.w, 0.0, 1.0), 2.0) * inside : 0.0;
        float a = 1.0 - (1.0 - rim) * (1.0 - catchv) * (1.0 - inner);
        gl_FragColor = vec4(a, a, a, a);
        return;
    }
    float cov = clamp(0.5 - sd, 0.0, 1.0);
    vec3 col = u_solid;
    if (u_mix.x < 0.999) {
        vec2 t = v_px / u_screen;
        vec3 b = texture2D(u_blur, (v_px - u_brect.xy) / u_brect.zw).rgb;
        float cloud = (texture2D(u_cloud, t).r - 128.0 / 255.0) / (127.0 / 255.0);
        float l = dot(b, vec3(0.2126, 0.7152, 0.0722));
        vec3 s = clamp(vec3(l) + (b - vec3(l)) * u_a.x, 0.0, 1.0);
        vec3 m = s * u_a.y + u_tint * (1.0 - u_a.y);
        m = m * (1.0 - u_a.z) + vec3(u_a.z);
        vec3 c = clamp(m + vec3(cloud * u_a.w), 0.0, 1.0);
        if (u_b.x > 0.0) {
            float want = c.g * u_b.x;
            if (c.b < want) {
                c.b = min(want, 1.0);
                c.g = min(c.g, c.b / u_b.x);
            }
        }
        if (u_b.y > 0.0) {
            float y = alum(c);
            if (y > u_b.y) {
                float k = u_b.y / y;
                c = vec3(aenc(alin(c.r) * k), aenc(alin(c.g) * k), aenc(alin(c.b) * k));
            }
        }
        if (u_b.z > 0.0) {
            float y = alum(c);
            if (y < u_b.z) {
                float k = (u_b.z - y) / (1.0 - y);
                c = vec3(aenc(alin(c.r) + (1.0 - alin(c.r)) * k), aenc(alin(c.g) + (1.0 - alin(c.g)) * k), aenc(alin(c.b) + (1.0 - alin(c.b)) * k));
            }
        }
        c = clamp(c + vec3(grain(v_px) * u_b.w), 0.0, 1.0);
        col = mix(c, u_solid, u_mix.x);
    }
    gl_FragColor = vec4(col, 1.0) * cov;
}
"#;

/// How a layer goes onto the frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Blend {
    /// replaces (the background)
    Opaque,
    /// replaces the colour and leaves the alpha alone: an opaque window's buffer (no read of what is under it)
    OpaqueRgb,
    /// straight alpha over
    Over,
    /// premultiplied alpha over: a client's buffer (wl_shm ARGB8888 is premultiplied)
    Premul,
    /// multiplies per channel by the image (a decoration's factor K)
    Mul,
    /// adds the image (a decoration's offset P)
    Add,
}

/// Geometry and painted material shared with the CPU edge-tile cache.
pub type RingKey = crate::shell::ssd_paint::EdgeTileKey;

fn rc(x: i32, y: i32, w: i32, h: i32) -> Rect {
    Rect {
        x,
        y,
        width: w.max(0) as u32,
        height: h.max(0) as u32,
    }
}

/// A layer's blur: two half-size images, the result in `ping`, and what it was made from.
struct BlurSlot {
    ping: Fbo,
    pong: Fbo,
    /// BL1983: the third image a partial re-blur works in (the result in `ping` must survive outside the changed part)
    tmp: Option<Fbo>,
    region: Rect,
    key: u64,
    radius: u32,
}

/// The blur: `region` of `src` at half size into `ping`, then three box blurs across and down (ping, pong, ping).
/// `progs`: the half-size and box programs and the quad's buffer.
/// BL4418: the downsampling factor of a blur image of `size` for `region`: 4 when the image is a quarter of the region, else 2.
fn down_factor(region: Rect, size: (u32, u32)) -> f32 {
    if size == (region.width.div_ceil(4), region.height.div_ceil(4)) && size != (region.width.div_ceil(2), region.height.div_ceil(2)) { 4.0 } else { 2.0 }
}

unsafe fn blur_passes(
    gl: &glow::Context,
    progs: (glow::Program, glow::Program, glow::Buffer),
    src: (glow::Texture, (u32, u32)),
    region: Rect,
    rad: f32,
    ping: &Fbo,
    pong: &Fbo,
) -> Result<()> {
    let (down, boxp, vbo) = progs;
    let (sw, sh) = ping.size;
    gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
    gl.viewport(0, 0, sw as i32, sh as i32);
    let full = [0.0, 0.0, sw as f32, sh as f32];
    gl.use_program(Some(down));
    bind_quad(gl, down);
    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(ping.fb));
    set4(gl, down, "u_rect", full);
    set2(gl, down, "u_size", [sw as f32, sh as f32]);
    set2(gl, down, "u_src_size", [src.1 .0 as f32, src.1 .1 as f32]);
    set4(gl, down, "u_region", rect4(region));
    gl.uniform_1_f32(gl.get_uniform_location(down, "u_factor").as_ref(), down_factor(region, ping.size));
    bind_tex(gl, down, "u_src", 0, src.0);
    gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
    gl.use_program(Some(boxp));
    bind_quad(gl, boxp);
    set4(gl, boxp, "u_rect", full);
    set2(gl, boxp, "u_size", [sw as f32, sh as f32]);
    set2(gl, boxp, "u_src_size", [sw as f32, sh as f32]);
    gl.uniform_1_f32(gl.get_uniform_location(boxp, "u_rad").as_ref(), rad);
    for _ in 0..3 {
        for (dir, from, to) in [([1.0, 0.0], ping, pong), ([0.0, 1.0], pong, ping)] {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(to.fb));
            set2(gl, boxp, "u_dir", dir);
            bind_tex(gl, boxp, "u_src", 0, from.tex);
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
        }
    }
    let err = gl.get_error();
    if err != glow::NO_ERROR {
        bail!("GL error {err:#x} in the blur");
    }
    Ok(())
}

/// The shader's `u_clamp`: the mix, then the tint colour in 0..1 (all zero for no clamp).
fn clamp_uniform(c: Option<crate::shell::glass::TintClamp>) -> [f32; 4] {
    c.map_or([0.0; 4], |c| [c.mix, c.tint[0] as f32 / 255.0, c.tint[1] as f32 / 255.0, c.tint[2] as f32 / 255.0])
}

fn intersect(a: Rect, b: Rect) -> Option<Rect> {
    let (x0, y0) = (a.x.max(b.x), a.y.max(b.y));
    let x1 = (a.x + a.width as i32).min(b.x + b.width as i32);
    let y1 = (a.y + a.height as i32).min(b.y + b.height as i32);
    (x1 > x0 && y1 > y0).then(|| Rect { x: x0, y: y0, width: (x1 - x0) as u32, height: (y1 - y0) as u32 })
}

fn bounding_rect(a: Rect, b: Rect) -> Rect {
    super::damage::bounding(a, b)
}

/// BL1983: the blur of `part` (half-size pixels x0, y0, x1, y1) only. Each pass is cut to what the passes after it read: the last
/// pass writes `part`, the one before it `part` plus the box radius across or down, and so on back to the half-size image. The
/// result goes into `ping` over `part` alone, so the rest of the last blur stays. Returns the pixels written by the last pass.
#[allow(clippy::too_many_arguments)]
unsafe fn blur_passes_part(
    gl: &glow::Context,
    progs: (glow::Program, glow::Program, glow::Buffer),
    src: (glow::Texture, (u32, u32)),
    region: Rect,
    rad: f32,
    slot: &BlurSlot,
    part: (u32, u32, u32, u32),
) -> Result<u64> {
    let (down, boxp, vbo) = progs;
    let tmp = slot.tmp.as_ref().ok_or_else(|| anyhow!("no third blur image"))?;
    let (sw, sh) = slot.ping.size;
    let r = rad.ceil() as u32;
    let (x0, y0, x1, y1) = part;
    let grow = |dx: u32, dy: u32| (x0.saturating_sub(dx), y0.saturating_sub(dy), (x1 + dx).min(sw), (y1 + dy).min(sh));
    let cut = |c: (u32, u32, u32, u32)| {
        gl.enable(glow::SCISSOR_TEST);
        gl.scissor(c.0 as i32, c.1 as i32, (c.2 - c.0) as i32, (c.3 - c.1) as i32);
    };
    gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
    gl.viewport(0, 0, sw as i32, sh as i32);
    let full = [0.0, 0.0, sw as f32, sh as f32];
    gl.use_program(Some(down));
    bind_quad(gl, down);
    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(slot.pong.fb));
    cut(grow(3 * r, 3 * r));
    set4(gl, down, "u_rect", full);
    set2(gl, down, "u_size", [sw as f32, sh as f32]);
    set2(gl, down, "u_src_size", [src.1 .0 as f32, src.1 .1 as f32]);
    set4(gl, down, "u_region", rect4(region));
    gl.uniform_1_f32(gl.get_uniform_location(down, "u_factor").as_ref(), 2.0);
    bind_tex(gl, down, "u_src", 0, src.0);
    gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
    gl.use_program(Some(boxp));
    bind_quad(gl, boxp);
    set4(gl, boxp, "u_rect", full);
    set2(gl, boxp, "u_size", [sw as f32, sh as f32]);
    set2(gl, boxp, "u_src_size", [sw as f32, sh as f32]);
    gl.uniform_1_f32(gl.get_uniform_location(boxp, "u_rad").as_ref(), rad);
    // (direction, from, to, the cut), the first pass first
    let steps = [
        ([1.0, 0.0], &slot.pong, tmp, grow(2 * r, 3 * r)),
        ([0.0, 1.0], tmp, &slot.pong, grow(2 * r, 2 * r)),
        ([1.0, 0.0], &slot.pong, tmp, grow(r, 2 * r)),
        ([0.0, 1.0], tmp, &slot.pong, grow(r, r)),
        ([1.0, 0.0], &slot.pong, tmp, grow(0, r)),
        ([0.0, 1.0], tmp, &slot.ping, grow(0, 0)),
    ];
    for (dir, from, to, c) in steps {
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(to.fb));
        cut(c);
        set2(gl, boxp, "u_dir", dir);
        bind_tex(gl, boxp, "u_src", 0, from.tex);
        gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
    }
    gl.disable(glow::SCISSOR_TEST);
    let err = gl.get_error();
    if err != glow::NO_ERROR {
        bail!("GL error {err:#x} in the partial blur");
    }
    Ok(((x1 - x0) as u64) * ((y1 - y0) as u64))
}

/// A texture with a framebuffer on it (the blur's half-size images).
struct Fbo {
    tex: glow::Texture,
    fb: glow::Framebuffer,
    size: (u32, u32),
}

/// A shadow profile texture's key (BL1984): the frame's size class, the pixels per logical pixel and each layer's blur (the edge term
/// depends on nothing else: the offset and the alpha are uniforms).
type ShadowProfKey = (u32, u32, [u64; 4], usize);

/// BL1984: the size class of a frame of this larger side (pixels): the next power of two, 64 at least. Every frame of a class shares
/// one profile texture, so a drag-resize inside a class builds nothing.
pub fn shadow_size_class(extent: u32) -> u32 {
    extent.max(64).next_power_of_two()
}

struct Tex {
    tex: glow::Texture,
    size: (u32, u32),
}

/// BL9803: a layer drawn this frame has no texture (evicted while a cache still says it is uploaded). Typed so the backend
/// can tell it from a GPU failure: the caches are dropped and the frame drawn again on the GPU, never a CPU fallback for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MissingLayer(pub u64);

impl std::fmt::Display for MissingLayer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "no texture for layer {:#x}", self.0)
    }
}

impl std::error::Error for MissingLayer {}

/// The overlay to blend: where (frame pixels), and whether it frosts over `blur` (frame pixels of the blurred image).
#[derive(Debug, Clone, Copy)]
pub struct OverlayPlace {
    pub rect: Rect,
    pub blur: Option<Rect>,
    /// Saturation and light/dark adaptation, matching the layered glass pass.
    pub material: Option<(f32, Option<bool>)>,
    /// The material's grain, in backdrop levels / 255 (`glass::backdrop_noise_amp`), 0 for none.
    pub noise: f32,
    /// BL2253: the runtime tint clamp, if the surface needs one.
    pub clamp: Option<crate::shell::glass::TintClamp>,
}

/// A premultiplied RGBA image placed in the frame: top-left corner (frame pixels), pixels, width, height.
pub type PlacedImage<'a> = ((i32, i32), &'a [u8], u32, u32);

/// What one frame draws (the textures are uploaded before, see `Scene::upload_*`).
pub struct SceneInputs<'a> {
    pub size: (u32, u32),
    pub overlay: Option<OverlayPlace>,
    /// the cursor: its top-left corner in frame pixels and a premultiplied RGBA image `w` x `h`
    pub cursor: Option<PlacedImage<'a>>,
    /// BL15: night light colour adjustment for GPU/CPU parity. Identity = no-op.
    pub adjust: crate::colour::DisplayAdjust,
}

pub struct Scene {
    compose: glow::Program,
    image: glow::Program,
    vbo: glow::Buffer,
    base: Option<Tex>,
    over: Option<Tex>,
    blur: Option<Tex>,
    cursor: Option<Tex>,
    /// AC3: the AI pointer overlay, an image of its own blended over the frame under the cursor (see `set_ai_overlay`)
    ai: Option<Tex>,
    ai_at: Option<(i32, i32, u32, u32)>,
    ai_px: Vec<u8>,
    /// a framebuffer to read a layer's texture from for a blit
    blit_fb: Option<glow::Framebuffer>,
    pub max_texture: u32,
    down: glow::Program,
    boxp: glow::Program,
    /// the blur's two half-size images; the result ends in `ping`
    ping: Option<Fbo>,
    pong: Option<Fbo>,
    /// the blur on the GPU is the backdrop (instead of an uploaded `blur`)
    gpu_blur: bool,
    /// SC3/LT2: glass shader compiled lazily on first use to avoid eager NVIDIA shader cache
    /// allocation at idle. Headless RSS drops when no glass surface exists.
    glass: Option<glow::Program>,
    vib: Option<glow::Program>,
    acr: Option<glow::Program>,
    /// The material of the next `draw_vibrancy` (lift, adaptation mode, cap, floor, strength): set by `set_vibrancy_material`, neutral after
    /// each draw (a title bar's blurred backdrop has none).
    vib_material: (f32, f32, [f32; 3]),
    /// BL2541: the grain of the next vibrancy draw (a title bar's), in backdrop levels / 255; reset after the draw
    vib_noise: f32,
    rounded: glow::Program,
    /// D09: the shadow's program (None where it does not compile: the CPU's decoration is then used) and the ring tiles' slices
    shadow: Option<glow::Program>,
    /// D09: the shadow read from profile textures (None where it does not compile), and the profiles by window size and theme
    shadow_prof: Option<glow::Program>,
    shadow_profiles: std::collections::HashMap<ShadowProfKey, Tex>,
    /// BL1865: profile textures built (one per size and elevation token) and the shadow layers in them
    pub(crate) shadow_builds: (u64, u64),
    /// BL1983: the frame's damage (None: whole), the half-size pixels the blurs wrote and the blurs made in part
    pub(crate) backdrop_damage: Option<Vec<Rect>>,
    pub(crate) blur_px: u64,
    pub(crate) blur_partial: u64,
    rings: std::collections::HashMap<RingKey, [Option<Tex>; 8]>,
    /// layered frames: the frame being built, the layers' textures by id and the layers' blurs by id
    scene: Option<Fbo>,
    /// row 919 pacing: the frame built straight in the target (a display buffer, with a texture view of the same
    /// memory for the blur), with no copy at the end: its framebuffer, texture and size, while a frame is built
    direct: Option<(glow::Framebuffer, glow::Texture, (u32, u32))>,
    /// OR20: the part of a direct frame being redrawn (GL's scissor box; the rest of the target is left as it is)
    scissor: Option<Rect>,
    layer_tex: std::collections::HashMap<u64, Tex>,
    /// BL2106: the layer textures that carry a mip chain (made by `mipmap_layer` after their upload): drawn trilinear, so a window
    /// preview at a third of its size is averaged, not sampled.
    mipped: std::collections::HashSet<glow::Texture>,
    /// BL2113: the area program (built on first use), the test hook that makes its build fail, and whether this spell of failure has been
    /// recorded (BL2114).
    pub(super) area: Option<glow::Program>,
    area_hook_fail: bool,
    area_reported: bool,
    /// the same textures for `gpu::readback`
    pub mirror: super::readback::Mirror,
    blurs: std::collections::HashMap<u64, BlurSlot>,
    /// BL5603: what each tagged layer last held (tag, width, height): see `upload_layer_tagged`
    upload_tags: std::collections::HashMap<u64, (u64, u32, u32)>,
    /// BL5603: how many tagged uploads actually ran (a static desktop makes none after the first frame)
    pub tagged_uploads: u64,
}

impl Scene {
    pub fn new(gl: &glow::Context) -> Result<Self> {
        unsafe {
            let compose = program(gl, VS, FS_COMPOSE)?;
            let image = program(gl, VS, FS_IMAGE)?;
            let down = program(gl, VS, FS_DOWN)?;
            let boxp = program(gl, VS, FS_BOX)?;
            // SC3/LT2: glass shader deferred to first use (lazy) to avoid eager NVIDIA shader cache allocation at idle.
            let rounded = program(gl, VS, FS_ROUNDED)?;
            let vbo = gl.create_buffer().map_err(|e| anyhow!(e))?;
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            let quad: [f32; 8] = [0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 1.0];
            let bytes: Vec<u8> = quad.iter().flat_map(|f| f.to_ne_bytes()).collect();
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, &bytes, glow::STATIC_DRAW);
            let max_texture = gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE).max(0) as u32;
            Ok(Self {
                compose,
                image,
                vbo,
                base: None,
                over: None,
                blur: None,
                cursor: None,
                ai: None,
                ai_at: None,
                ai_px: Vec::new(),
                max_texture,
                down,
                boxp,
                ping: None,
                pong: None,
                gpu_blur: false,
                glass: None,
                vib: None,
                acr: None,
                vib_material: (0.0, 0.0, [78.0, 178.0, 0.75]),
                vib_noise: 0.0,
                rounded,
                // SC3/LT2: shadow shaders deferred to first use (lazy) to avoid eager NVIDIA shader cache at idle.
                shadow: None,
                shadow_prof: None,
                shadow_profiles: Default::default(),
                shadow_builds: (0, 0),
                backdrop_damage: None,
                blur_px: 0,
                blur_partial: 0,
                rings: Default::default(),
                scene: None,
                direct: None,
                scissor: None,
                blit_fb: None,
                layer_tex: Default::default(),
                mipped: Default::default(),
                area: None,
                area_hook_fail: false,
                area_reported: false,
                mirror: Default::default(),
                blurs: Default::default(),
                upload_tags: Default::default(),
                tagged_uploads: 0,
            })
        }
    }

    /// The desktop under the overlay (RGBA, `w` x `h`): rows `rows` (all when None) are new.
    pub fn upload_base(
        &mut self,
        gl: &glow::Context,
        px: &[u8],
        w: u32,
        h: u32,
        rows: Option<(u32, u32)>,
    ) -> Result<()> {
        upload(gl, &mut self.base, px, w, h, rows)
    }

    /// The overlay's buffer; `rows` (y0..y1) when only those changed since the last upload of the same size.
    pub fn upload_overlay(
        &mut self,
        gl: &glow::Context,
        px: &[u8],
        w: u32,
        h: u32,
        rows: Option<(u32, u32)>,
    ) -> Result<()> {
        upload(gl, &mut self.over, px, w, h, rows)
    }

    pub fn upload_blur(&mut self, gl: &glow::Context, px: &[u8], w: u32, h: u32) -> Result<()> {
        self.gpu_blur = false;
        upload(gl, &mut self.blur, px, w, h, None)
    }

    /// CG4: blur `region` (frame pixels, inside the frame) of the desktop texture on the GPU with box radius
    /// `radius` (frame pixels, as glass::blurred_region): the backdrop the overlay frosts over until the next call.
    pub fn blur_base(&mut self, gl: &glow::Context, region: Rect, radius: u32) -> Result<()> {
        let Some(base) = &self.base else {
            bail!("no desktop texture");
        };
        let src = (base.tex, base.size);
        let (sw, sh) = (region.width.div_ceil(2), region.height.div_ceil(2));
        if sw == 0 || sh == 0 {
            bail!("empty blur region");
        }
        let rad = crate::shell::glass::box_radius(radius).clamp(1.0, 63.0);
        unsafe {
            for slot in [&mut self.ping, &mut self.pong] {
                if slot.as_ref().is_none_or(|f| f.size != (sw, sh)) {
                    if let Some(old) = slot.take() {
                        gl.delete_framebuffer(old.fb);
                        gl.delete_texture(old.tex);
                    }
                    *slot = Some(fbo(gl, sw, sh)?);
                }
            }
            gl.disable(glow::BLEND);
            let (ping, pong) = (self.ping.as_ref().unwrap(), self.pong.as_ref().unwrap());
            blur_passes(
                gl,
                (self.down, self.boxp, self.vbo),
                src,
                region,
                rad,
                ping,
                pong,
            )?;
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        }
        self.gpu_blur = true;
        Ok(())
    }

    /// The frame being built in layers: its texture (frame size) bound for drawing, the viewport set.
    pub fn begin_layers(&mut self, gl: &glow::Context, w: u32, h: u32) -> Result<()> {
        unsafe {
            if self.scene.as_ref().is_none_or(|f| f.size != (w, h)) {
                if let Some(old) = self.scene.take() {
                    gl.delete_framebuffer(old.fb);
                    gl.delete_texture(old.tex);
                }
                self.scene = Some(fbo(gl, w, h)?);
            }
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.scene.as_ref().unwrap().fb));
            gl.viewport(0, 0, w as i32, h as i32);
            gl.disable(glow::DEPTH_TEST);
            gl.disable(glow::SCISSOR_TEST);
        }
        Ok(())
    }

    /// The frame built straight in `fb` (whose pixels `tex` shows, for the blur), `w` x `h`: no copy at the end.
    pub fn begin_layers_direct(
        &mut self,
        gl: &glow::Context,
        fb: glow::Framebuffer,
        tex: glow::Texture,
        w: u32,
        h: u32,
    ) {
        self.direct = Some((fb, tex, (w, h)));
        self.scissor = None;
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fb));
            gl.viewport(0, 0, w as i32, h as i32);
            gl.disable(glow::DEPTH_TEST);
            gl.disable(glow::SCISSOR_TEST);
        }
    }

    /// OR20: redraw only `part` of the frame begun with `begin_layers_direct`: every draw is clipped to it, so the rest of
    /// the target keeps what it had. The frame's own end (`finish_direct`) lifts it.
    pub fn set_scissor(&mut self, gl: &glow::Context, part: Rect) {
        self.scissor = Some(part);
        unsafe { apply_scissor(gl, Some(part)) };
    }

    /// Lift the clip of `set_scissor`: draws reach the whole target again.
    pub fn clear_scissor(&mut self, gl: &glow::Context) {
        self.scissor = None;
        unsafe { apply_scissor(gl, None) };
    }

    /// AC3: the AI pointer overlay for the frames drawn from now on: a premultiplied RGBA image `w` x `h` at `at` (frame
    /// pixels), or `None` for none. It is blended over the frame, under the cursor, by every way a frame ends.
    pub fn set_ai_overlay(&mut self, img: Option<PlacedImage>) {
        match img {
            Some(((x, y), px, w, h)) => {
                self.ai_at = Some((x, y, w, h));
                self.ai_px.clear();
                self.ai_px.extend_from_slice(px);
            }
            None => self.ai_at = None,
        }
    }

    /// Blend the AI overlay over the target (`size`), inside each of `clips` (none: everywhere it reaches).
    fn blit_ai(
        &mut self,
        gl: &glow::Context,
        size: (u32, u32),
        clips: &[Rect],
        mask_alpha: bool,
    ) -> Result<()> {
        let Some((x, y, w, h)) = self.ai_at else {
            return Ok(());
        };
        let px = std::mem::take(&mut self.ai_px);
        let up = upload(gl, &mut self.ai, &px, w, h, None);
        self.ai_px = px;
        up?;
        unsafe {
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));
            let p = self.image;
            gl.use_program(Some(p));
            bind_quad(gl, p);
            gl.enable(glow::BLEND);
            gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
            if mask_alpha {
                gl.color_mask(true, true, true, false);
            }
            let r = [x as f32, y as f32, w as f32, h as f32];
            set4(gl, p, "u_rect", r);
            set4(gl, p, "u_img_rect", r);
            set2(gl, p, "u_size", [size.0 as f32, size.1 as f32]);
            bind_tex(gl, p, "u_img", 0, self.ai.as_ref().unwrap().tex);
            if clips.is_empty() {
                gl.disable(glow::SCISSOR_TEST);
                gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            }
            for c in clips {
                apply_scissor(gl, Some(*c));
                gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            }
            gl.color_mask(true, true, true, true);
            gl.disable(glow::BLEND);
            gl.disable(glow::SCISSOR_TEST);
        }
        Ok(())
    }

    /// End a frame built straight in its target: the cursor on top, then wait for the GPU.
    /// `clips` are the parts of the frame that were redrawn (disjoint): the cursor goes on top inside each, so one that is
    /// still in the buffer under a part not redrawn is not blended twice; empty: the whole frame was drawn.
    pub fn finish_direct(
        &mut self,
        gl: &glow::Context,
        cursor: Option<PlacedImage>,
        clips: &[Rect],
    ) -> Result<()> {
        let (fb, _, (w, h)) = self
            .direct
            .take()
            .ok_or_else(|| anyhow!("no frame being built"))?;
        // the cursor goes on top inside the scissor box set for this frame (if any); lifted after it
        self.scissor = None;
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fb));
            gl.viewport(0, 0, w as i32, h as i32);
        }
        self.blit_ai(gl, (w, h), clips, true)?;
        unsafe {
            if let Some(((cx, cy), px, cw, ch)) = cursor {
                upload(gl, &mut self.cursor, px, cw, ch, None)?;
                gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));
                let p = self.image;
                gl.use_program(Some(p));
                bind_quad(gl, p);
                gl.enable(glow::BLEND);
                gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
                gl.color_mask(true, true, true, false);
                let r = [cx as f32, cy as f32, cw as f32, ch as f32];
                set4(gl, p, "u_rect", r);
                set4(gl, p, "u_img_rect", r);
                set2(gl, p, "u_size", [w as f32, h as f32]);
                bind_tex(gl, p, "u_img", 0, self.cursor.as_ref().unwrap().tex);
                if clips.is_empty() {
                    gl.disable(glow::SCISSOR_TEST);
                    gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
                }
                for c in clips {
                    apply_scissor(gl, Some(*c));
                    gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
                }
                gl.color_mask(true, true, true, true);
                gl.disable(glow::BLEND);
            }
            gl.disable(glow::SCISSOR_TEST);
            gl.finish();
            let err = gl.get_error();
            if err != glow::NO_ERROR {
                bail!("GL error {err:#x}");
            }
        }
        Ok(())
    }

    /// How many layer textures are held (tests).
    #[cfg(test)]
    pub fn layer_count(&self) -> usize {
        self.layer_tex.len()
    }

    /// Whether layer `id` has a texture of `w` x `h`.
    pub fn has_layer(&self, id: u64, w: u32, h: u32) -> bool {
        self.layer_tex.get(&id).is_some_and(|t| t.size == (w, h))
    }

    /// Upload layer `id`'s image (`rows`: only those changed, same size).
    /// BL5603: upload layer `id` only when what `tag` names (or its size) changed since the last tagged upload; true when it uploaded. An untagged
    /// upload of the same layer forgets the tag, so the two never disagree.
    pub fn upload_layer_tagged(&mut self, gl: &glow::Context, id: u64, px: &[u8], w: u32, h: u32, tag: u64) -> Result<bool> {
        if self.upload_tags.get(&id) == Some(&(tag, w, h)) && self.has_layer(id, w, h) {
            return Ok(false);
        }
        self.upload_layer(gl, id, px, w, h, None)?;
        self.upload_tags.insert(id, (tag, w, h));
        self.tagged_uploads += 1;
        Ok(true)
    }

    /// Upload layer `id`'s image (`rows`: only those changed, same size).
    pub fn upload_layer(
        &mut self,
        gl: &glow::Context,
        id: u64,
        px: &[u8],
        w: u32,
        h: u32,
        rows: Option<(u32, u32)>,
    ) -> Result<()> {
        self.upload_tags.remove(&id);
        let mut slot = self.layer_tex.remove(&id);
        if let Some(t) = slot.as_ref() {
            self.mipped.remove(&t.tex); // BL2106: the old mip levels no longer match
        }
        let r = upload(gl, &mut slot, px, w, h, rows);
        match slot {
            Some(t) => {
                self.mirror
                    .borrow_mut()
                    .insert(id, (t.tex, t.size.0, t.size.1));
                self.layer_tex.insert(id, t);
            }
            None => {
                self.mirror.borrow_mut().remove(&id);
            }
        }
        r
    }

    /// BL2114: the test hook: with it set the area shader build "fails" (the previews then take the software area filter, and the
    /// fall is recorded); clearing it lets the next draw build the shader again.
    pub fn set_area_shader_hook(&mut self, fail: bool) {
        self.area_hook_fail = fail;
    }

    /// BL2113: is the area shader usable now? Builds it on first use. A failure (or the hook) is recorded once per spell
    /// (BL2114) and answers false; a later success clears the spell.
    pub fn area_ready(&mut self, gl: &glow::Context) -> bool {
        let failure = if self.area_hook_fail {
            Some("area shader build failed (test hook)".to_string())
        } else if self.area.is_some() {
            None
        } else {
            match unsafe { program(gl, VS, FS_AREA) } {
                Ok(p) => {
                    self.area = Some(p);
                    None
                }
                Err(e) => Some(format!("area shader build failed: {e}")),
            }
        };
        match failure {
            None => {
                self.area_reported = false;
                true
            }
            Some(reason) => {
                if !self.area_reported {
                    self.area_reported = true;
                    crate::telemetry::note_preview_degraded(&reason);
                }
                false
            }
        }
    }

    /// BL2113: would a snapshot of `src` texels placed over `place` be a reduction the area shader takes?
    pub fn wants_area(src: (u32, u32), place: [f32; 4]) -> bool {
        if place[2] <= 0.0 || place[3] <= 0.0 {
            return false;
        }
        let r = (src.0 as f32 / place[2]).max(src.1 as f32 / place[3]);
        r > AREA_MIN_REDUCTION && r <= AREA_MAX_REDUCTION
    }

    /// BL2106: give layer `id`'s texture its mip chain (the layer must be uploaded): a preview drawn smaller than the window then
    /// samples the averaged level, as the CPU's area filter does. Call after each upload of a snapshot that is drawn reduced.
    /// BL9807: draw the premultiplied texture `tex` over `place` (pixels of layer `id`'s own texture), replacing what is there
    /// but only inside `parts`, then make the layer's mip chain again: a thumbnail's content refreshed on the GPU, with no
    /// read back to the CPU and no upload. Leaves no framebuffer bound.
    pub fn draw_into_layer(&mut self, gl: &glow::Context, id: u64, tex: glow::Texture, place: Rect, parts: &[Rect]) -> Result<()> {
        let (target, (w, h)) = match self.layer_tex.get(&id) {
            Some(t) => (t.tex, t.size),
            None => return Err(anyhow::Error::new(MissingLayer(id))),
        };
        let complete = unsafe {
            let fb = gl.create_framebuffer().map_err(|e| anyhow!(e))?;
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fb));
            gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(target), 0);
            let complete = gl.check_framebuffer_status(glow::FRAMEBUFFER) == glow::FRAMEBUFFER_COMPLETE;
            if complete {
                gl.viewport(0, 0, w as i32, h as i32);
                gl.disable(glow::SCISSOR_TEST);
                for part in parts {
                    self.draw_texture_part(gl, tex, place, *part, Blend::Opaque, (w, h))?;
                }
            }
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            gl.delete_framebuffer(fb);
            complete
        };
        if !complete {
            return Err(anyhow!("layer {id:#x} cannot be drawn into"));
        }
        self.mipmap_layer(gl, id);
        Ok(())
    }

    /// BL9951: layer `id`'s image reduced to `dw` x `dh` by the GPU and read back (premultiplied RGBA), without the `pad` pixels around
    /// it: a window's small picture for the overview's strips, without its 16 MB crossing to the CPU. None when it cannot be drawn.
    pub fn reduce_layer(&mut self, gl: &glow::Context, id: u64, pad: u32, (dw, dh): (u32, u32)) -> Option<Vec<u8>> {
        let (tex, src) = self.layer_tex.get(&id).map(|t| (t.tex, t.size))?;
        let (iw, ih) = (src.0.checked_sub(2 * pad)?, src.1.checked_sub(2 * pad)?);
        if iw == 0 || ih == 0 || dw == 0 || dh == 0 {
            return None;
        }
        let (kx, ky) = (dw as f32 / iw as f32, dh as f32 / ih as f32);
        // the whole image placed so that what is inside the pad fills the target
        let place = [-(pad as f32) * kx, -(pad as f32) * ky, src.0 as f32 * kx, src.1 as f32 * ky];
        let area = Self::wants_area(src, place) && self.area_ready(gl);
        let p = if area { self.area? } else { self.image };
        let mut out = vec![0u8; (dw * dh * 4) as usize];
        unsafe {
            let target = gl.create_texture().ok()?;
            gl.bind_texture(glow::TEXTURE_2D, Some(target));
            gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, dw as i32, dh as i32, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None));
            for k in [glow::TEXTURE_MIN_FILTER, glow::TEXTURE_MAG_FILTER] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, k, glow::NEAREST as i32);
            }
            let Ok(fb) = gl.create_framebuffer() else {
                gl.delete_texture(target);
                return None;
            };
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fb));
            gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(target), 0);
            let complete = gl.check_framebuffer_status(glow::FRAMEBUFFER) == glow::FRAMEBUFFER_COMPLETE;
            if complete {
                gl.viewport(0, 0, dw as i32, dh as i32);
                gl.disable(glow::SCISSOR_TEST);
                gl.disable(glow::BLEND);
                gl.color_mask(true, true, true, true);
                gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));
                gl.use_program(Some(p));
                bind_quad(gl, p);
                set4(gl, p, "u_rect", [0.0, 0.0, dw as f32, dh as f32]);
                set4(gl, p, "u_img_rect", place);
                set2(gl, p, "u_size", [dw as f32, dh as f32]);
                if area {
                    set2(gl, p, "u_tex", [src.0 as f32, src.1 as f32]);
                }
                gl.uniform_1_f32(gl.get_uniform_location(p, "u_fade").as_ref(), 0.0);
                gl.uniform_1_f32(gl.get_uniform_location(p, "u_neutral").as_ref(), 0.0);
                bind_tex(gl, p, "u_img", 0, tex);
                let (min, mag) = match (area, self.mipped.contains(&tex)) {
                    (true, _) => (glow::NEAREST, glow::NEAREST),
                    (false, true) => (glow::LINEAR_MIPMAP_LINEAR, glow::LINEAR),
                    (false, false) => (glow::LINEAR, glow::LINEAR),
                };
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, min as i32);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, mag as i32);
                gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
                gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
                gl.read_pixels(0, 0, dw as i32, dh as i32, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelPackData::Slice(Some(&mut out)));
            }
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            gl.delete_framebuffer(fb);
            gl.delete_texture(target);
            complete.then_some(out)
        }
    }

    pub fn mipmap_layer(&mut self, gl: &glow::Context, id: u64) {
        let Some(t) = self.layer_tex.get(&id) else { return };
        unsafe {
            gl.bind_texture(glow::TEXTURE_2D, Some(t.tex));
            gl.generate_mipmap(glow::TEXTURE_2D);
        }
        self.mipped.insert(t.tex);
    }

    /// Replace rows `y0..y0 + rows.len() / (w * 4)` of layer `id`'s texture (which must exist, `w` x `h`) with `rows`.
    pub fn upload_layer_rows(
        &mut self,
        gl: &glow::Context,
        id: u64,
        rows: &[u8],
        (w, h): (u32, u32),
        y0: u32,
    ) -> Result<()> {
        let t = self
            .layer_tex
            .get(&id)
            .filter(|t| t.size == (w, h))
            .ok_or_else(|| anyhow!("no texture of {w}x{h} for layer {id:#x}"))?;
        let n = rows.len() as u32 / (w * 4);
        if n == 0 || y0 + n > h || rows.len() != (n * w * 4) as usize {
            bail!("rows {y0}+{n} do not fit a {w}x{h} texture");
        }
        unsafe {
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            gl.bind_texture(glow::TEXTURE_2D, Some(t.tex));
            gl.tex_sub_image_2d(
                glow::TEXTURE_2D,
                0,
                0,
                y0 as i32,
                w as i32,
                n as i32,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(Some(rows)),
            );
        }
        Ok(())
    }

    /// Forget layers and blurs not in `keep` (closed windows, gone clients).
    pub fn retain_layers(&mut self, gl: &glow::Context, keep: &std::collections::HashSet<u64>) {
        let gone: Vec<u64> = self
            .layer_tex
            .keys()
            .filter(|k| !keep.contains(k))
            .copied()
            .collect();
        for k in gone {
            self.mirror.borrow_mut().remove(&k);
            if let Some(t) = self.layer_tex.remove(&k) {
                unsafe { gl.delete_texture(t.tex) };
            }
        }
        let gone: Vec<u64> = self
            .blurs
            .keys()
            .filter(|k| !keep.contains(k))
            .copied()
            .collect();
        for k in gone {
            if let Some(b) = self.blurs.remove(&k) {
                unsafe {
                    for f in [b.ping, b.pong].into_iter().chain(b.tmp) {
                        gl.delete_framebuffer(f.fb);
                        gl.delete_texture(f.tex);
                    }
                }
            }
        }
    }

    /// Whether windows' shadows and frames are drawn by the GPU (the shadow program compiled).
    /// SC3/LT2: with lazy shadow compilation this always returns true once the GL context exists;
    /// the program is compiled on first shadow draw rather than at Scene::new.
    pub fn has_gpu_decoration(&self) -> bool {
        true
    }

    /// D09, BL1984: the profile texture of a window's shadow: the edge terms of its layers, made once per size class and theme (not per
    /// size). Returns the texture, the shadow's extent (x0, y0, width, height relative to the frame), the texture's width and the
    /// range R the texture covers on either side of an edge. None when it does not fit a texture.
    fn shadow_profile(
        &mut self,
        gl: &glow::Context,
        frame: Rect,
        layers: &[(f64, f64, f64)],
        k: u32,
    ) -> Option<(glow::Texture, [f32; 4], f32, f32)> {
        // SC3/LT2: lazy shadow_prof — compile on first use to avoid eager NVIDIA shader cache at idle.
        if layers.len() > 4 {
            return None;
        }
        if self.shadow_prof.is_none() {
            // SAFETY: GL context is current and valid at this call site (inside shadow_profile).
            self.shadow_prof = unsafe { program(gl, VS, FS_SHADOW_PROF) }
                .map_err(|e| tracing::warn!(error = %e, "CG2: the shadow-profile program did not compile; the plain shadow program is used"))
                .ok();
        }
        if self.shadow_prof.is_none() {
            return None;
        }
        let kf = k.max(1) as f64;
        let side = layers
            .iter()
            .map(|&(_, b, _)| b * kf * 1.5)
            .fold(0.0, f64::max)
            .ceil() as i32;
        let reach = layers
            .iter()
            .map(|&(oy, b, _)| oy.abs() * kf + b * kf * 1.5)
            .fold(0.0, f64::max)
            .ceil() as i32;
        let (x0, y0) = (-side, -side);
        let (mw, mh) = (
            (frame.width as i32 + 2 * side).max(1) as u32,
            (frame.height as i32 + side + reach).max(1) as u32,
        );
        // every position the shader reads is within `range` of an edge: x and y run over the frame and its margin, and the second
        // read of a span is a whole frame length back
        let class = shadow_size_class(frame.width.max(frame.height));
        let range = class as i32 + reach + side;
        let pw = (2 * range) as u32;
        if pw > self.max_texture {
            return None;
        }
        let mut bits = [0u64; 4];
        for (i, &(_, b, _)) in layers.iter().enumerate() {
            bits[i] = b.to_bits();
        }
        let key: ShadowProfKey = (class, k, bits, layers.len());
        if !self.shadow_profiles.contains_key(&key) {
            // the edge term of each layer at every position -range .. range (texel i is the position i - range + 0.5), as 16-bit
            // values in two rows
            let mut px = vec![0u8; (pw * 2 * 4) as usize];
            for (l, &(_, blur, _)) in layers.iter().enumerate() {
                let sigma = blur * kf / 2.0;
                for i in 0..pw {
                    let u = i as f64 - range as f64 + 0.5;
                    let e = crate::windows::motion::coverage(u, 0.0, 1.0e12, sigma);
                    let q = (e.clamp(0.0, 1.0) * 65535.0).round() as u32;
                    px[(i as usize) * 4 + l] = (q >> 8) as u8;
                    px[(pw as usize + i as usize) * 4 + l] = (q & 255) as u8;
                }
            }
            if self.shadow_profiles.len() >= 24 {
                for (_, t) in self.shadow_profiles.drain() {
                    unsafe { gl.delete_texture(t.tex) };
                }
            }
            let mut slot = None;
            upload(gl, &mut slot, &px, pw, 2, None).ok()?;
            self.shadow_profiles.insert(key, slot?);
            self.shadow_builds.0 += 1;
            self.shadow_builds.1 += layers.len() as u64;
        }
        let t = self.shadow_profiles.get(&key)?;
        Some((t.tex, [x0 as f32, y0 as f32, mw as f32, mh as f32], pw as f32, range as f32))
    }

    /// Draw the shadow factor of a window box `frame` (frame pixels) over `part` with `Blend::Mul`. `layers` are the theme's
    /// (y offset, blur, alpha) in logical pixels, `k` the pixels per logical pixel, `radius` the corner radius in
    /// frame pixels. At most four layers (the caller checks `shadow_fits`).
    #[allow(clippy::too_many_arguments)]
    pub fn draw_shadow_part(
        &mut self,
        gl: &glow::Context,
        frame: Rect,
        radius: f32,
        layers: &[(f64, f64, f64)],
        tint: [u8; 3],
        k: u32,
        part: Rect,
        size: (u32, u32),
        strength: f32,
    ) -> Result<()> {
        // SC3/LT2: lazy shadow — compile on first use to avoid eager NVIDIA shader cache at idle.
        if self.shadow.is_none() {
            // SAFETY: GL context is current and valid at this call site (inside draw_shadow_part).
            self.shadow = unsafe { program(gl, VS, FS_SHADOW) }
                .map_err(|e| tracing::warn!(error = %e, "CG2: the shadow program did not compile; the CPU's decoration is used"))
                .ok();
        }
        let Some(p) = self.shadow else {
            bail!("no shadow program");
        };
        if part.width == 0 || part.height == 0 {
            return Ok(());
        }
        let kf = k.max(1) as f64;
        let prof = self.shadow_profile(gl, frame, layers, k);
        let (p, prof) = match (self.shadow_prof, prof) {
            (Some(pp), Some((t, dom, pw, range))) => (pp, Some((t, dom, pw, range))),
            _ => (p, None),
        };
        unsafe {
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));
            gl.use_program(Some(p));
            bind_quad(gl, p);
            if let Some((t, dom, pw, range)) = prof {
                bind_tex(gl, p, "u_prof", 0, t);
                set4(gl, p, "u_dom", dom);
                gl.uniform_1_f32(gl.get_uniform_location(p, "u_pw").as_ref(), pw);
                gl.uniform_1_f32(gl.get_uniform_location(p, "u_R").as_ref(), range);
            }
            gl.enable(glow::BLEND);
            gl.blend_func(glow::ZERO, glow::SRC_COLOR);
            gl.color_mask(true, true, true, false);
            set4(gl, p, "u_rect", rect4(part));
            set2(gl, p, "u_size", [size.0 as f32, size.1 as f32]);
            set4(gl, p, "u_frame", rect4(frame));
            gl.uniform_1_f32(gl.get_uniform_location(p, "u_rad").as_ref(), radius);
            gl.uniform_3_f32(
                gl.get_uniform_location(p, "u_tint").as_ref(),
                tint[0] as f32 / 255.0,
                tint[1] as f32 / 255.0,
                tint[2] as f32 / 255.0,
            );
            gl.uniform_1_f32(gl.get_uniform_location(p, "u_str").as_ref(), strength);
            gl.uniform_1_f32(
                gl.get_uniform_location(p, "u_n").as_ref(),
                layers.len().min(4) as f32,
            );
            let mut lay = [0f32; 12];
            for (i, &(oy, blur, a)) in layers.iter().take(4).enumerate() {
                lay[i * 3] = (oy * kf) as f32;
                lay[i * 3 + 1] = (blur * kf / 2.0) as f32;
                lay[i * 3 + 2] = a as f32;
            }
            gl.uniform_3_f32_slice(gl.get_uniform_location(p, "u_lay[0]").as_ref(), &lay);
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            gl.color_mask(true, true, true, true);
            gl.disable(glow::BLEND);
        }
        Ok(())
    }

    /// Draw the ring and border tile (premultiplied RGBA `tile`, `side` x `side`, `reach` from the corner) around the box
    /// `frame` (the window's border box, one ring's width in from the tile's edge) over `part`, as nine slices: the
    /// corners 1:1 and the middle row and column stretched (`draw_edge_tile` on the CPU). `scale` fades the tile (the focus
    /// fade). `key` names the tile for the cache.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_ring_part(
        &mut self,
        gl: &glow::Context,
        key: RingKey,
        make: impl FnOnce() -> Option<Vec<u8>>,
        frame: Rect,
        k: u32,
        scale: f32,
        part: Rect,
        size: (u32, u32),
    ) -> Result<()> {
        // the tile's size as `ssd_paint::edge_tile` makes it
        let reach = ((key.1 + 2) * k) as i32;
        let side = (2 * reach + 1) as u32;
        let ki = k as i32;
        let (x0, y0) = (frame.x - ki, frame.y - ki);
        let (fw, fh) = (frame.width as i32 + 2 * ki, frame.height as i32 + 2 * ki);
        let (mid_w, mid_h) = (fw - 2 * reach, fh - 2 * reach);
        if mid_w < 0 || mid_h < 0 || scale <= 0.0 {
            return Ok(());
        }
        let far = reach + 1;
        let thick = (((crate::ssd::border_w() + 1) * k) as i32 + 1).min(reach);
        // (source x, y, w, h in the tile) -> destination rect
        let slices: [((i32, i32, i32, i32), Rect); 8] = [
            ((0, 0, reach, reach), rc(x0, y0, reach, reach)),
            (
                (far, 0, reach, reach),
                rc(x0 + fw - reach, y0, reach, reach),
            ),
            (
                (0, far, reach, reach),
                rc(x0, y0 + fh - reach, reach, reach),
            ),
            (
                (far, far, reach, reach),
                rc(x0 + fw - reach, y0 + fh - reach, reach, reach),
            ),
            ((reach, 0, 1, thick), rc(x0 + reach, y0, mid_w, thick)),
            (
                (reach, far + reach - thick, 1, thick),
                rc(x0 + reach, y0 + fh - thick, mid_w, thick),
            ),
            ((0, reach, thick, 1), rc(x0, y0 + reach, thick, mid_h)),
            (
                (far + reach - thick, reach, thick, 1),
                rc(x0 + fw - thick, y0 + reach, thick, mid_h),
            ),
        ];
        if !self.rings.contains_key(&key) {
            // BL1345: sampled edge palettes are transient. Bound GPU textures
            // and release evicted GL objects instead of retaining every phase.
            if self.rings.len() >= 128 {
                if let Some(old) = self.rings.keys().next().copied() {
                    if let Some(tiles) = self.rings.remove(&old) {
                        for tile in tiles.into_iter().flatten() {
                            unsafe {
                                gl.delete_texture(tile.tex);
                            }
                        }
                    }
                }
            }
            let Some(data) = make() else {
                return Ok(());
            };
            if data.len() < (side * side * 4) as usize {
                return Ok(());
            }
            let mut texs: [Option<Tex>; 8] = Default::default();
            for (i, ((sx, sy, sw, sh), _)) in slices.iter().enumerate() {
                let mut px = Vec::with_capacity((sw * sh * 4) as usize);
                for y in *sy..*sy + *sh {
                    let a = ((y as u32 * side + *sx as u32) * 4) as usize;
                    px.extend_from_slice(&data[a..a + *sw as usize * 4]);
                }
                upload(gl, &mut texs[i], &px, *sw as u32, *sh as u32, None)?;
            }
            self.rings.insert(key, texs);
        }
        let texs: Vec<glow::Texture> = self.rings[&key]
            .iter()
            .filter_map(|t| t.as_ref().map(|t| t.tex))
            .collect();
        if texs.len() != 8 {
            return Ok(());
        }
        for (tex, (_, dest)) in texs.into_iter().zip(slices.iter()) {
            let Some(vis) = crate::gpu::layers::intersect(*dest, part) else {
                continue;
            };
            self.draw_faded(gl, tex, *dest, vis, scale, size)?;
        }
        Ok(())
    }

    /// A premultiplied texture over `place`, the part `part` of it, at `scale` of its opacity, over the frame.
    fn draw_faded(
        &mut self,
        gl: &glow::Context,
        tex: glow::Texture,
        place: Rect,
        part: Rect,
        scale: f32,
        size: (u32, u32),
    ) -> Result<()> {
        unsafe {
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));
            let p = self.image;
            gl.use_program(Some(p));
            bind_quad(gl, p);
            gl.enable(glow::BLEND);
            gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
            gl.color_mask(true, true, true, false);
            set4(gl, p, "u_rect", rect4(part));
            set4(gl, p, "u_img_rect", rect4(place));
            set2(gl, p, "u_size", [size.0 as f32, size.1 as f32]);
            gl.uniform_1_f32(
                gl.get_uniform_location(p, "u_fade").as_ref(),
                1.0 - scale.clamp(0.0, 1.0),
            );
            bind_tex(gl, p, "u_img", 0, tex);
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            gl.uniform_1_f32(gl.get_uniform_location(p, "u_fade").as_ref(), 0.0);
            gl.color_mask(true, true, true, true);
            gl.disable(glow::BLEND);
        }
        Ok(())
    }

    /// BL2596: layer `id` (a premultiplied image) at `rect`, at `opacity` of its strength, over the frame.
    pub fn draw_layer_faded(&mut self, gl: &glow::Context, id: u64, rect: Rect, opacity: f32, size: (u32, u32)) -> Result<()> {
        let tex = self.layer_tex.get(&id).ok_or_else(|| anyhow::Error::new(MissingLayer(id)))?.tex;
        self.draw_faded(gl, tex, rect, rect, opacity, size)
    }

    /// Draw layer `id` at `rect` (frame pixels) into the frame being built (`size`).
    /// Draw the part `part` of layer `id` placed over `place` (frame pixels).
    pub fn draw_layer_part(
        &mut self,
        gl: &glow::Context,
        id: u64,
        place: Rect,
        part: Rect,
        blend: Blend,
        size: (u32, u32),
    ) -> Result<()> {
        let tex = self
            .layer_tex
            .get(&id)
            .ok_or_else(|| anyhow::Error::new(MissingLayer(id)))?
            .tex;
        self.draw_texture_part(gl, tex, place, part, blend, size)
    }

    /// Copy `part` (frame pixels) of layer `id`, a texture the size of the frame placed at its origin, into the frame being
    /// built with glBlitFramebuffer: the same pixels as drawing it opaque, with no shader (the scissor box still applies).
    pub fn blit_layer_part(&mut self, gl: &glow::Context, id: u64, part: Rect) -> Result<()> {
        if part.width == 0 || part.height == 0 {
            return Ok(());
        }
        let tex = self
            .layer_tex
            .get(&id)
            .ok_or_else(|| anyhow::Error::new(MissingLayer(id)))?
            .tex;
        let (fb, _, _) = self.direct.ok_or_else(|| anyhow!("no frame being built"))?;
        unsafe {
            let rfb = match self.blit_fb {
                Some(f) => f,
                None => {
                    let f = gl.create_framebuffer().map_err(|e| anyhow!(e))?;
                    self.blit_fb = Some(f);
                    f
                }
            };
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(rfb));
            gl.framebuffer_texture_2d(
                glow::READ_FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                Some(tex),
                0,
            );
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(fb));
            let (x1, y1) = (part.x + part.width as i32, part.y + part.height as i32);
            gl.blit_framebuffer(
                part.x,
                part.y,
                x1,
                y1,
                part.x,
                part.y,
                x1,
                y1,
                glow::COLOR_BUFFER_BIT,
                glow::NEAREST,
            );
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fb));
        }
        Ok(())
    }

    pub fn draw_layer(
        &mut self,
        gl: &glow::Context,
        id: u64,
        rect: Rect,
        blend: Blend,
        size: (u32, u32),
    ) -> Result<()> {
        let tex = self
            .layer_tex
            .get(&id)
            .ok_or_else(|| anyhow::Error::new(MissingLayer(id)))?
            .tex;
        self.draw_texture(gl, tex, rect, blend, size)
    }

    /// A layer's texture (to draw it by `draw_rounded`).
    pub fn layer_texture(&self, id: u64) -> Result<glow::Texture> {
        Ok(self
            .layer_tex
            .get(&id)
            .ok_or_else(|| anyhow::Error::new(MissingLayer(id)))?
            .tex)
    }

    /// A window's client buffer at `rect`, straight alpha over the frame, its corners cut to `radii` (top, bottom; frame
    /// pixels). The corners' squares are the only pixels that pay for the cut.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_rounded(
        &mut self,
        gl: &glow::Context,
        tex: glow::Texture,
        rect: Rect,
        radii: (u32, u32),
        size: (u32, u32),
        opaque: bool,
        skip: &[Rect],
    ) -> Result<u32> {
        self.draw_rounded_opacity(gl, tex, rect, radii, size, opaque, skip, 1.0)
    }

    /// Scale premultiplied RGB and alpha at draw time; the texture stays original.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_rounded_opacity(
        &mut self,
        gl: &glow::Context,
        tex: glow::Texture,
        rect: Rect,
        radii: (u32, u32),
        size: (u32, u32),
        opaque: bool,
        skip: &[Rect],
        opacity: f32,
    ) -> Result<u32> {
        // an opaque buffer replaces what is under it: the blend (a read of the frame for every pixel) is not needed
        let opacity = opacity.clamp(0.0, 1.0);
        let blend = if opaque && opacity >= 1.0 {
            Blend::OpaqueRgb
        } else {
            Blend::Premul
        };
        let (rt, rb) = (radii.0.min(rect.width / 2), radii.1.min(rect.width / 2));
        if rt == 0 && rb == 0 || rect.height <= rt + rb {
            if super::layers::hidden_by(rect, size, skip) {
                return Ok(1);
            }
            if opacity < 1.0 {
                self.draw_faded(gl, tex, rect, rect, opacity, size)?;
            } else {
                self.draw_texture(gl, tex, rect, blend, size)?;
            }
            return Ok(0);
        }
        let (x, y, w, h) = (rect.x, rect.y, rect.width, rect.height);
        let part = |px: i32, py: i32, pw: u32, ph: u32| Rect {
            x: px,
            y: py,
            width: pw,
            height: ph,
        };
        // the bands between the corners and the rows without any; one that lies wholly under an opaque part of a window
        // above is not drawn (a pile of maximised windows costs the top one's pass, not one per window)
        let mut skipped = 0;
        for p in super::layers::rounded_bands(rect, (rt, rb)) {
            if super::layers::hidden_by(p, size, skip) {
                skipped += 1;
                continue;
            }
            if opacity < 1.0 {
                self.draw_faded(gl, tex, rect, p, opacity, size)?;
            } else {
                self.draw_texture_part(gl, tex, rect, p, blend, size)?;
            }
        }
        let corners = [
            (part(x, y, rt, rt), rt),
            (part(x + (w - rt) as i32, y, rt, rt), rt),
            (part(x, y + (h - rb) as i32, rb, rb), rb),
            (part(x + (w - rb) as i32, y + (h - rb) as i32, rb, rb), rb),
        ];
        unsafe {
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));
            let p = self.rounded;
            gl.use_program(Some(p));
            gl.uniform_1_f32(gl.get_uniform_location(p, "u_opacity").as_ref(), opacity);
            bind_quad(gl, p);
            gl.enable(glow::BLEND);
            // premultiplied: the shader scales colour and alpha by the corner's coverage
            gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
            gl.color_mask(true, true, true, false);
            set2(gl, p, "u_size", [size.0 as f32, size.1 as f32]);
            set4(gl, p, "u_img_rect", rect4(rect));
            bind_tex(gl, p, "u_img", 0, tex);
            for (c, r) in corners {
                if r == 0 {
                    continue;
                }
                if super::layers::hidden_by(c, size, skip) {
                    skipped += 1;
                    continue;
                }
                // the square of the corner's own circle, inside the window's box
                set4(gl, p, "u_clip", rect4(rect));
                if let Some(loc) = gl.get_uniform_location(p, "u_r") {
                    gl.uniform_1_f32(Some(&loc), r as f32);
                }
                set4(gl, p, "u_rect", rect4(c));
                gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            }
            gl.color_mask(true, true, true, true);
            gl.disable(glow::BLEND);
        }
        Ok(skipped)
    }

    /// Draw any texture (CG3: a client's imported dmabuf) at `rect` into the frame being built.
    pub fn draw_texture(
        &mut self,
        gl: &glow::Context,
        tex: glow::Texture,
        rect: Rect,
        blend: Blend,
        size: (u32, u32),
    ) -> Result<()> {
        self.draw_texture_part(gl, tex, rect, rect, blend, size)
    }

    /// D09: a window in motion: the premultiplied texture `tex`, placed over `place` (fractional frame pixels; the
    /// part of it that shows is `part`), bilinear, at `opacity`, over what is in the frame. The same draw as the CPU's
    /// `windows::motion::draw_bands`.
    pub fn draw_snapshot(
        &mut self,
        gl: &glow::Context,
        tex: glow::Texture,
        place: [f32; 4],
        part: [f32; 4],
        opacity: f32,
        size: (u32, u32),
        src: (u32, u32),
    ) {
        if part[2] <= 0.0 || part[3] <= 0.0 {
            return;
        }
        // BL2113: a reduction is drawn by the area shader (the exact box filter); anything else, or without the shader, as before
        if Self::wants_area(src, place) && self.area_ready(gl) {
            let p = self.area.expect("area_ready built it");
            unsafe {
                gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));
                gl.use_program(Some(p));
                bind_quad(gl, p);
                gl.enable(glow::BLEND);
                gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
                gl.color_mask(true, true, true, false);
                set4(gl, p, "u_rect", part);
                set4(gl, p, "u_img_rect", place);
                set2(gl, p, "u_size", [size.0 as f32, size.1 as f32]);
                set2(gl, p, "u_tex", [src.0 as f32, src.1 as f32]);
                gl.uniform_1_f32(gl.get_uniform_location(p, "u_fade").as_ref(), 1.0 - opacity.clamp(0.0, 1.0));
                gl.uniform_1_f32(gl.get_uniform_location(p, "u_neutral").as_ref(), 0.0);
                bind_tex(gl, p, "u_img", 0, tex);
                for k in [glow::TEXTURE_MIN_FILTER, glow::TEXTURE_MAG_FILTER] {
                    gl.tex_parameter_i32(glow::TEXTURE_2D, k, glow::NEAREST as i32);
                }
                gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
                gl.color_mask(true, true, true, true);
                gl.disable(glow::BLEND);
            }
            return;
        }
        unsafe {
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));
            let p = self.image;
            gl.use_program(Some(p));
            bind_quad(gl, p);
            gl.enable(glow::BLEND);
            gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
            gl.color_mask(true, true, true, false);
            set4(gl, p, "u_rect", part);
            set4(gl, p, "u_img_rect", place);
            set2(gl, p, "u_size", [size.0 as f32, size.1 as f32]);
            gl.uniform_1_f32(
                gl.get_uniform_location(p, "u_fade").as_ref(),
                1.0 - opacity.clamp(0.0, 1.0),
            );
            gl.uniform_1_f32(gl.get_uniform_location(p, "u_neutral").as_ref(), 0.0);
            bind_tex(gl, p, "u_img", 0, tex);
            // BL2106: a texture with a mip chain is minified trilinear (at 1:1 or larger this picks the full level, as before)
            let min = if self.mipped.contains(&tex) { glow::LINEAR_MIPMAP_LINEAR } else { glow::LINEAR };
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, min as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            // every other draw of the image program takes the image as it is
            gl.uniform_1_f32(gl.get_uniform_location(p, "u_fade").as_ref(), 0.0);
            gl.color_mask(true, true, true, true);
            gl.disable(glow::BLEND);
        }
    }

    /// Draw the part `part` (frame pixels) of a texture placed over `place` (row 919 pacing: a decoration's strips
    /// around an opaque window, the background around an opaque window, instead of whole 4K passes).
    pub fn draw_texture_part(
        &mut self,
        gl: &glow::Context,
        tex: glow::Texture,
        place: Rect,
        part: Rect,
        blend: Blend,
        size: (u32, u32),
    ) -> Result<()> {
        if part.width == 0 || part.height == 0 {
            return Ok(());
        }
        let rect = part;
        unsafe {
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));
            let p = self.image;
            gl.use_program(Some(p));
            bind_quad(gl, p);
            match blend {
                Blend::Opaque | Blend::OpaqueRgb => gl.disable(glow::BLEND),
                Blend::Over => {
                    gl.enable(glow::BLEND);
                    gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
                }
                Blend::Premul => {
                    gl.enable(glow::BLEND);
                    gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
                }
                Blend::Mul => {
                    gl.enable(glow::BLEND);
                    gl.blend_func(glow::ZERO, glow::SRC_COLOR);
                }
                Blend::Add => {
                    gl.enable(glow::BLEND);
                    gl.blend_func(glow::ONE, glow::ONE);
                }
            }
            // Opaque coverage can cull the background: initialize alpha as well.
            gl.color_mask(true, true, true, matches!(blend, Blend::Opaque | Blend::OpaqueRgb));
            set4(gl, p, "u_rect", rect4(rect));
            set4(gl, p, "u_img_rect", rect4(place));
            set2(gl, p, "u_size", [size.0 as f32, size.1 as f32]);
            bind_tex(gl, p, "u_img", 0, tex);
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            gl.color_mask(true, true, true, true);
            gl.disable(glow::BLEND);
        }
        Ok(())
    }

    /// Blur `region` of the frame built so far for layer `id`, unless its blur was made from the same `key` and radius. Returns
    /// whether it blurred. Leaves the frame bound for drawing again.
    pub fn blur_scene(
        &mut self,
        gl: &glow::Context,
        id: u64,
        region: Rect,
        radius: u32,
        key: u64,
    ) -> Result<bool> {
        self.blur_from(gl, id, region, radius, key, None, 2)
    }

    /// BL4418: `blur_scene` made at 1/`factor` resolution (2 or 4): the window acrylic's wide blur at a quarter of the pixels, so its
    /// cost stays below the narrow half-resolution blur it replaced (Intel UHD 620). The CPU frame does the same (`glass::blurred_region_down`).
    pub fn blur_scene_down(&mut self, gl: &glow::Context, id: u64, region: Rect, radius: u32, key: u64, factor: u32) -> Result<bool> {
        self.blur_from(gl, id, region, radius, key, None, factor)
    }

    /// `blur_scene` of layer `layer`'s texture (the background: the desktop with no window on it) instead of the frame being built:
    /// a vibrancy region blurs the desktop, never the windows under its own window.
    pub fn blur_layer(
        &mut self,
        gl: &glow::Context,
        id: u64,
        layer: u64,
        region: Rect,
        radius: u32,
        key: u64,
    ) -> Result<bool> {
        self.blur_from(gl, id, region, radius, key, Some(layer), 2)
    }

    /// BL5603: `blur_layer` at a quarter of the resolution: for a backdrop that is already the heavily blurred wallpaper (window glass), where half
    /// resolution only spends the Intel laptop's fill rate.
    pub fn blur_layer_down(&mut self, gl: &glow::Context, id: u64, layer: u64, region: Rect, radius: u32, key: u64) -> Result<bool> {
        self.blur_from(gl, id, region, radius, key, Some(layer), 4)
    }

    fn blur_from(
        &mut self,
        gl: &glow::Context,
        id: u64,
        region: Rect,
        radius: u32,
        key: u64,
        layer: Option<u64>,
        factor: u32,
    ) -> Result<bool> {
        let f = if factor == 4 { 4 } else { 2 };
        let (sw, sh) = (region.width.div_ceil(f), region.height.div_ceil(f));
        if sw == 0 || sh == 0 {
            bail!("empty blur region");
        }
        if self
            .blurs
            .get(&id)
            .is_some_and(|b| b.key == key && b.radius == radius && b.ping.size == (sw, sh))
        {
            return Ok(false);
        }
        // BL1983: the pixels behind changed in part only: blur that part and what it reaches, keep the rest of the last blur
        // (a quarter-resolution blur is always made whole)
        let partial = match (&self.backdrop_damage, layer) {
            (Some(d), None) if f == 2 => self
                .blurs
                .get(&id)
                .filter(|b| b.region == region && b.radius == radius && b.ping.size == (sw, sh))
                .and_then(|_| {
                    let ch = d.iter().filter_map(|r| intersect(*r, region)).reduce(bounding_rect)?;
                    let (lx, ly) = ((ch.x - region.x) as u32, (ch.y - region.y) as u32);
                    let (x0, y0) = (lx / 2, ly / 2);
                    let (x1, y1) = ((lx + ch.width).div_ceil(2).min(sw), (ly + ch.height).div_ceil(2).min(sh));
                    let rad = crate::shell::glass::box_radius(radius).clamp(1.0, 63.0).ceil() as u32;
                    let reach = 3 * rad + 2;
                    let ww = (x1 + reach).min(sw) - x0.saturating_sub(reach);
                    let hh = (y1 + reach).min(sh) - y0.saturating_sub(reach);
                    // a change that reaches most of the blur is cheaper whole
                    // BL2226: the part to redo is the change grown by what the blur reads around it (3 box passes of `rad`). It
                    // used to be the bare change, which was exact only because the item rects of what changed carried a shadow
                    // reach (128 px for the old e3) wider than the blur's; the shorter canonical e3 reach (56 px) exposed it.
                    (ww as u64 * hh as u64 * 2 <= sw as u64 * sh as u64)
                        .then_some((x0.saturating_sub(reach), y0.saturating_sub(reach), (x1 + reach).min(sw), (y1 + reach).min(sh)))
                }),
            _ => None,
        };
        let (frame_tex, scene_fb, scene_size) = match self.direct {
            Some((fb, tex, size)) => (tex, fb, size),
            None => {
                let sc = self
                    .scene
                    .as_ref()
                    .ok_or_else(|| anyhow!("no frame being built"))?;
                (sc.tex, sc.fb, sc.size)
            }
        };
        // the source of the blur: the frame so far, or one layer's texture
        let (src_tex, src_size) = match layer {
            None => (frame_tex, scene_size),
            Some(l) => {
                let t = self.layer_tex.get(&l).ok_or_else(|| anyhow!("no layer {l} to blur"))?;
                (t.tex, t.size)
            }
        };
        let rad = crate::shell::glass::box_radius_down(radius, f).clamp(1.0, 63.0);
        unsafe {
            if self.blurs.get(&id).is_none_or(|b| b.ping.size != (sw, sh)) {
                if let Some(b) = self.blurs.remove(&id) {
                    for f in [b.ping, b.pong].into_iter().chain(b.tmp) {
                        gl.delete_framebuffer(f.fb);
                        gl.delete_texture(f.tex);
                    }
                }
                let slot = BlurSlot {
                    ping: fbo(gl, sw, sh)?,
                    pong: fbo(gl, sw, sh)?,
                    tmp: None,
                    region,
                    key,
                    radius,
                };
                self.blurs.insert(id, slot);
            }
            let slot = self.blurs.get_mut(&id).unwrap();
            slot.key = key;
            slot.radius = radius;
            slot.region = region;
            gl.disable(glow::BLEND);
            // the blur is built whole, whatever part of the frame is being redrawn
            gl.disable(glow::SCISSOR_TEST);
            if let Some(part) = partial {
                if slot.tmp.is_none() {
                    slot.tmp = Some(fbo(gl, sw, sh)?);
                }
                let px = blur_passes_part(gl, (self.down, self.boxp, self.vbo), (src_tex, src_size), region, rad, slot, part)?;
                self.blur_px += px;
                self.blur_partial += 1;
            } else {
                blur_passes(
                    gl,
                    (self.down, self.boxp, self.vbo),
                    (src_tex, src_size),
                    region,
                    rad,
                    &slot.ping,
                    &slot.pong,
                )?;
                self.blur_px += sw as u64 * sh as u64;
            }
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(scene_fb));
            gl.viewport(0, 0, scene_size.0 as i32, scene_size.1 as i32);
            apply_scissor(gl, self.scissor);
        }
        Ok(true)
    }

    /// The lift and the adaptation the next `draw_vibrancy` applies to its blurred backdrop: `adapt` None for none, `Some(dark)` the
    /// theme's side, with the material's (cap, floor, strength).
    pub fn set_vibrancy_material(&mut self, lift: f32, adapt: Option<bool>, params: (f32, f32, f32)) {
        let mode = match adapt {
            None => 0.0,
            Some(true) => 1.0,
            Some(false) => 2.0,
        };
        self.vib_material = (lift, mode, [params.0, params.1, params.2]);
    }

    /// BL2541: the grain of the next vibrancy draw (a window title bar's material), in backdrop levels / 255.
    pub fn set_vibrancy_noise(&mut self, noise: f32) {
        self.vib_noise = noise;
    }

    /// Draw the vibrancy material of one region of a window: the blur `id` made by `blur_scene` for `region` (frame pixels), saturated
    /// by `sat`, under `tint` at `alpha`, with a top highlight of `hi` along the top `hi_h` pixels, cut to the rounded corners
    /// (`corners`: top, bottom) of the window's client rect `win`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_vibrancy(
        &mut self,
        gl: &glow::Context,
        id: u64,
        region: Rect,
        size: (u32, u32),
        sat: f32,
        tint: [u8; 3],
        alpha: f32,
        hi: f32,
        hi_h: u32,
        win: Rect,
        corners: (u32, u32),
        weight: f32,
        k_weight: Option<(u64, Rect, f32)>,
    ) -> Result<()> {
        let k_tex = k_weight.and_then(|(lid, _, _)| self.layer_texture(lid).ok());
        let blur = self
            .blurs
            .get(&id)
            .ok_or_else(|| anyhow!("no blur for layer {id:#x}"))?
            .ping
            .tex;
        unsafe {
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));
            let p = *self.vib.get_or_insert_with(|| program(gl, VS, FS_VIB).expect("vibrancy shader must compile"));
            gl.use_program(Some(p));
            bind_quad(gl, p);
            gl.enable(glow::BLEND);
            gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
            gl.color_mask(true, true, true, false);
            set4(gl, p, "u_rect", rect4(region));
            set4(gl, p, "u_blur_rect", rect4(region));
            set2(gl, p, "u_size", [size.0 as f32, size.1 as f32]);
            gl.uniform_1_f32(gl.get_uniform_location(p, "u_sat").as_ref(), sat);
            set3(gl, p, "u_tint", [tint[0] as f32 / 255.0, tint[1] as f32 / 255.0, tint[2] as f32 / 255.0]);
            let (vlift, vmode, vp) = self.vib_material;
            gl.uniform_1_f32(gl.get_uniform_location(p, "u_vlift").as_ref(), vlift);
            set4(gl, p, "u_vadapt", [vmode, vp[0], vp[1], vp[2]]);
            self.vib_material = (0.0, 0.0, [78.0, 178.0, 0.75]);
            gl.uniform_1_f32(gl.get_uniform_location(p, "u_vnoise").as_ref(), self.vib_noise);
            self.vib_noise = 0.0;
            gl.uniform_1_f32(gl.get_uniform_location(p, "u_alpha").as_ref(), alpha);
            gl.uniform_1_f32(gl.get_uniform_location(p, "u_hi").as_ref(), hi);
            gl.uniform_1_f32(gl.get_uniform_location(p, "u_hi_h").as_ref(), hi_h as f32);
            set4(gl, p, "u_win", rect4(win));
            set2(gl, p, "u_corner", [corners.0 as f32, corners.1 as f32]);
            gl.uniform_1_f32(gl.get_uniform_location(p, "u_w").as_ref(), weight);
            bind_tex(gl, p, "u_blur", 0, blur);
            // the K image of a frosted title bar gives the weight pixel by pixel; unit 1 holds the blur when there is none
            bind_tex(gl, p, "u_k", 1, k_tex.unwrap_or(blur));
            set4(gl, p, "u_k_rect", k_weight.map_or([0.0, 0.0, 1.0, 1.0], |(_, r, _)| rect4(r)));
            gl.uniform_1_f32(gl.get_uniform_location(p, "u_use_k").as_ref(), if k_tex.is_some() { 1.0 } else { 0.0 });
            gl.uniform_1_f32(gl.get_uniform_location(p, "u_k_alpha").as_ref(), k_weight.map_or(1.0, |(_, _, alpha)| alpha));
            gl.active_texture(glow::TEXTURE0);
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            gl.color_mask(true, true, true, true);
            gl.disable(glow::BLEND);
        }
        Ok(())
    }

    /// Whether blur `id` exists (BL4411).
    pub fn blurs_has(&self, id: u64) -> bool {
        self.blurs.contains_key(&id)
    }

    /// BL4411: the window acrylic of `win` (frame pixels), over the blur `blur_id` of what lies behind it (made by `blur_scene` over
    /// `blur_rect`) and the cloud layer `cloud_id`; `solid_mix` toward the opaque fallback (1: Reduce transparency); `rim` draws only the 1 px
    /// rim of alpha `rim_alpha`. Cut to the window's corners `corners` (top, bottom).
    #[allow(clippy::too_many_arguments)]
    pub fn draw_acrylic(
        &mut self,
        gl: &glow::Context,
        blur_id: Option<u64>,
        blur_rect: Rect,
        cloud_id: u64,
        win: Rect,
        corners: (u32, u32),
        size: (u32, u32),
        t: &crate::window_acrylic::Tokens,
        solid_mix: f32,
        rim: bool,
    ) -> Result<()> {
        let cloud = self.layer_texture(cloud_id)?;
        // under Reduce transparency there is no blur: the shader reads only the solid colour, any texture will do
        let blur = match blur_id {
            Some(b) => self.blurs.get(&b).ok_or_else(|| anyhow!("no blur for layer {b:#x}"))?.ping.tex,
            None => cloud,
        };
        let solid = crate::window_acrylic::solid(t);
        unsafe {
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));
            let p = *self.acr.get_or_insert_with(|| program(gl, VS, FS_ACRYLIC).expect("acrylic shader must compile"));
            gl.use_program(Some(p));
            bind_quad(gl, p);
            gl.enable(glow::BLEND);
            gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
            gl.color_mask(true, true, true, false);
            // the quad covers the window and the rim's AA
            set4(gl, p, "u_rect", rect4(win));
            set2(gl, p, "u_size", [size.0 as f32, size.1 as f32]);
            set2(gl, p, "u_screen", [size.0 as f32, size.1 as f32]);
            set4(gl, p, "u_win", rect4(win));
            set4(gl, p, "u_brect", rect4(blur_rect));
            set2(gl, p, "u_corner", [corners.0 as f32, corners.1 as f32]);
            set4(gl, p, "u_a", [t.saturation, t.wallpaper, t.lift, t.cloud_gain]);
            set4(gl, p, "u_b", [t.hue_pull, t.lum_cap, t.lum_floor, crate::window_acrylic::GRAIN_AMP_LEVELS / 255.0]);
            set3(gl, p, "u_tint", t.tint);
            set3(gl, p, "u_solid", [solid[0] as f32 / 255.0, solid[1] as f32 / 255.0, solid[2] as f32 / 255.0]);
            set2(gl, p, "u_mix", [solid_mix, t.rim_alpha]);
            set4(gl, p, "u_c", [t.catch_alpha, t.catch_px, t.inner_alpha, t.inner_px]);
            gl.uniform_1_f32(gl.get_uniform_location(p, "u_mode").as_ref(), if rim { 1.0 } else { 0.0 });
            bind_tex(gl, p, "u_blur", 0, blur);
            bind_tex(gl, p, "u_cloud", 1, cloud);
            gl.active_texture(glow::TEXTURE0);
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            gl.color_mask(true, true, true, true);
            gl.disable(glow::BLEND);
        }
        Ok(())
    }

    /// Draw layer `id` frosted over its blur (made by `blur_scene` for `region`).
    pub fn draw_glass(
        &mut self,
        gl: &glow::Context,
        id: u64,
        rect: Rect,
        region: Rect,
        size: (u32, u32),
        saturation: f32,
        corners: (u32, u32),
        adapt: Option<bool>,
        noise: f32,
        clamp: Option<crate::shell::glass::TintClamp>,
        lift: f32,
        force: bool,
        // BL9367 (astra49/desktop-bar-rim): 1 px inner rim highlight alpha for glass surfaces
        // that carry a rim_light token (the top bar's material.bar). 0.0 for no rim.
        rim_alpha: f32,
    ) -> Result<()> {
        let tex = self
            .layer_tex
            .get(&id)
            .ok_or_else(|| anyhow::Error::new(MissingLayer(id)))?
            .tex;
        let blur = self
            .blurs
            .get(&id)
            .ok_or_else(|| anyhow!("no blur for layer {id:#x}"))?
            .ping
            .tex;
        unsafe {
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));
            // SC3/LT2: lazy glass shader — compile on first use to avoid eager NVIDIA shader cache at idle.
            let p = *self.glass.get_or_insert_with(|| {
                program(gl, VS, FS_GLASS).expect("glass shader must compile")
            });
            gl.use_program(Some(p));
            bind_quad(gl, p);
            gl.enable(glow::BLEND);
            gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
            gl.color_mask(true, true, true, false);
            set4(gl, p, "u_rect", rect4(rect));
            set4(gl, p, "u_blur_rect", rect4(region));
            set2(gl, p, "u_size", [size.0 as f32, size.1 as f32]);
            gl.uniform_1_f32(gl.get_uniform_location(p, "u_sat").as_ref(), saturation);
            set2(gl, p, "u_corner", [corners.0 as f32, corners.1 as f32]);
            let mode = match adapt {
                None => 0.0,
                Some(true) => 1.0,
                Some(false) => 2.0,
            };
            gl.uniform_1_f32(gl.get_uniform_location(p, "u_lift").as_ref(), if adapt.is_some() { crate::shell::glass::frost_lift() } else { 0.0 });
            let (cap, floor, strength) = crate::shell::glass::adapt_params();
            set4(gl, p, "u_adapt", [mode, cap, floor, strength]);
            gl.uniform_1_f32(gl.get_uniform_location(p, "u_noise").as_ref(), noise);
            set4(gl, p, "u_clamp", clamp_uniform(clamp));
            gl.uniform_1_f32(gl.get_uniform_location(p, "u_dlift").as_ref(), lift);
            gl.uniform_1_f32(gl.get_uniform_location(p, "u_force").as_ref(), if force { 1.0 } else { 0.0 });
            // BL9367 (astra49/desktop-bar-rim): the 1 px inner rim highlight alpha for glass
            // surfaces that carry a rim_light token (the top bar's material.bar).
            gl.uniform_1_f32(gl.get_uniform_location(p, "u_rim").as_ref(), rim_alpha);
            bind_tex(gl, p, "u_img", 0, tex);
            bind_tex(gl, p, "u_blur", 1, blur);
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            gl.color_mask(true, true, true, true);
            gl.disable(glow::BLEND);
        }
        Ok(())
    }

    /// Put the frame built in layers into `fb` with the cursor on top, and wait for the GPU.
    pub fn finish_layers(
        &mut self,
        gl: &glow::Context,
        fb: Option<glow::Framebuffer>,
        size: (u32, u32),
        cursor: Option<PlacedImage>,
        slide: Option<(u64, f32, f32)>,
        fade: Option<(u64, f32)>,
        stationary: &[Rect],
    ) -> Result<()> {
        let scene_tex = self
            .scene
            .as_ref()
            .ok_or_else(|| anyhow!("no frame being built"))?
            .tex;
        let (w, h) = size;
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, fb);
            gl.viewport(0, 0, w as i32, h as i32);
            gl.disable(glow::BLEND);
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));
            let p = self.image;
            gl.use_program(Some(p));
            bind_quad(gl, p);
            set4(gl, p, "u_rect", [0.0, 0.0, w as f32, h as f32]);
            set4(gl, p, "u_img_rect", [0.0, 0.0, w as f32, h as f32]);
            set2(gl, p, "u_size", [w as f32, h as f32]);
            match slide {
                // workspace.switch: the outgoing picture whole, the new workspace over it, shifted `off` px to the side it comes from
                // and fading in (`alpha`): a premultiplied over with the fade as the image program's `u_fade`
                Some((from_id, off, alpha)) if self.layer_tex.contains_key(&from_id) => {
                    let from_tex = self.layer_tex[&from_id].tex;
                    bind_tex(gl, p, "u_img", 0, from_tex);
                    gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
                    gl.enable(glow::BLEND);
                    gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
                    set4(gl, p, "u_rect", [off, 0.0, w as f32, h as f32]);
                    set4(gl, p, "u_img_rect", [off, 0.0, w as f32, h as f32]);
                    gl.uniform_1_f32(gl.get_uniform_location(p, "u_fade").as_ref(), 1.0 - alpha.clamp(0.0, 1.0));
                    gl.uniform_1_f32(gl.get_uniform_location(p, "u_neutral").as_ref(), 0.0);
                    bind_tex(gl, p, "u_img", 0, scene_tex);
                    gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
                    gl.uniform_1_f32(gl.get_uniform_location(p, "u_fade").as_ref(), 0.0);
                    gl.disable(glow::BLEND);
                    // BL1639: `stationary` windows do not move during the transition: their frames are copied back from the unslid
                    // new workspace, over the slide
                    set4(gl, p, "u_rect", [0.0, 0.0, w as f32, h as f32]);
                    set4(gl, p, "u_img_rect", [0.0, 0.0, w as f32, h as f32]);
                    bind_tex(gl, p, "u_img", 0, scene_tex);
                    for r in stationary {
                        apply_scissor(gl, Some(*r));
                        gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
                    }
                    apply_scissor(gl, None);
                }
                _ => {
                    bind_tex(gl, p, "u_img", 0, scene_tex);
                    gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
                }
            }
        }
        // the appearance crossfade: the old frame over the new look, fading out (`alpha_old`)
        if let Some((from_id, alpha_old)) = fade {
            if let Some(t) = self.layer_tex.get(&from_id) {
                let from_tex = t.tex;
                unsafe {
                    let p = self.image;
                    gl.use_program(Some(p));
                    bind_quad(gl, p);
                    set4(gl, p, "u_rect", [0.0, 0.0, w as f32, h as f32]);
                    set4(gl, p, "u_img_rect", [0.0, 0.0, w as f32, h as f32]);
                    set2(gl, p, "u_size", [w as f32, h as f32]);
                    gl.enable(glow::BLEND);
                    gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
                    gl.uniform_1_f32(gl.get_uniform_location(p, "u_fade").as_ref(), 1.0 - alpha_old.clamp(0.0, 1.0));
                    gl.uniform_1_f32(gl.get_uniform_location(p, "u_neutral").as_ref(), 0.0);
                    bind_tex(gl, p, "u_img", 0, from_tex);
                    gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
                    gl.uniform_1_f32(gl.get_uniform_location(p, "u_fade").as_ref(), 0.0);
                    gl.disable(glow::BLEND);
                }
            }
        }
        self.blit_ai(gl, size, &[], false)?;
        unsafe {
            let p = self.image;
            gl.use_program(Some(p));
            bind_quad(gl, p);
            if let Some(((cx, cy), px, cw, ch)) = cursor {
                upload(gl, &mut self.cursor, px, cw, ch, None)?;
                gl.enable(glow::BLEND);
                gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
                let r = [cx as f32, cy as f32, cw as f32, ch as f32];
                set4(gl, p, "u_rect", r);
                set4(gl, p, "u_img_rect", r);
                bind_tex(gl, p, "u_img", 0, self.cursor.as_ref().unwrap().tex);
                gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
                gl.disable(glow::BLEND);
            }
            // OR20: gl.flush() submits all pending GPU commands without stalling the CPU.
            // The DRM page flip's implicit fence ensures the GPU work completes before
            // scanout, so gl.finish()'s synchronous stall is unnecessary and was the
            // dominant cost in the raster phase (p95 27.94 ms at 4K). The backend's
            // wait_flip already synchronises on the previous flip's completion.
            gl.flush();
            let err = gl.get_error();
            if err != glow::NO_ERROR {
                bail!("GL error {err:#x}");
            }
        }
        Ok(())
    }

    /// Layer `id`'s blur (layered frames), half size, RGBA (tests).
    #[cfg(test)]
    pub fn read_layer_blur(&self, gl: &glow::Context, id: u64) -> Option<(Vec<u8>, (u32, u32))> {
        let f = &self.blurs.get(&id)?.ping;
        read_fbo(gl, f)
    }

    /// The GPU blur's half-size image, RGBA (tests).
    #[cfg(test)]
    pub fn read_blur(&self, gl: &glow::Context) -> Option<(Vec<u8>, (u32, u32))> {
        let f = self.ping.as_ref()?;
        let (w, h) = f.size;
        let mut out = vec![0u8; (w * h * 4) as usize];
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(f.fb));
            gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
            gl.read_pixels(
                0,
                0,
                w as i32,
                h as i32,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelPackData::Slice(Some(&mut out)),
            );
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        }
        Some((out, (w, h)))
    }

    /// Draw the frame into `fb` (None: the default framebuffer).
    pub fn draw(
        &mut self,
        gl: &glow::Context,
        fb: Option<glow::Framebuffer>,
        inp: &SceneInputs,
    ) -> Result<()> {
        let Some(base) = &self.base else {
            bail!("no desktop texture");
        };
        let (w, h) = inp.size;
        unsafe {
            // SC9 diagnostic: log FBO binding and viewport for NVIDIA readback path debugging.
            // A blank GPU frame (only clear colour) indicates the FBO isn't bound or the
            // shader program failed to link. Log these so the test machine diagnostics can identify the cause.
            tracing::info!(
                target: "gpu_scene",
                fbo = ?fb,
                viewport_w = w,
                viewport_h = h,
                base_w = base.size.0,
                base_h = base.size.1,
                "SC9: scene.draw binding FBO and drawing base quad"
            );
            gl.bind_framebuffer(glow::FRAMEBUFFER, fb);
            // Verify FBO is complete after binding
            let fbo_status = gl.check_framebuffer_status(glow::FRAMEBUFFER);
            if fbo_status != glow::FRAMEBUFFER_COMPLETE {
                tracing::error!(
                    target: "gpu_scene",
                    status = format_args!("{fbo_status:#x}"),
                    fbo = ?fb,
                    "SC9: FBO incomplete after bind in scene.draw"
                );
                bail!("FBO incomplete in scene.draw: {fbo_status:#x}");
            }
            gl.viewport(0, 0, w as i32, h as i32);
            gl.disable(glow::BLEND);
            gl.disable(glow::DEPTH_TEST);
            gl.disable(glow::SCISSOR_TEST);
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));

            let p = self.compose;
            gl.use_program(Some(p));
            bind_quad(gl, p);
            set4(gl, p, "u_rect", [0.0, 0.0, w as f32, h as f32]);
            set2(gl, p, "u_size", [w as f32, h as f32]);
            bind_tex(gl, p, "u_base", 0, base.tex);
            let (or, br, frost) = match (inp.overlay, &self.over) {
                (Some(o), Some(t)) => {
                    bind_tex(gl, p, "u_over", 1, t.tex);
                    let blur_tex = if self.gpu_blur {
                        self.ping.as_ref().map(|f| f.tex)
                    } else {
                        self.blur.as_ref().map(|t| t.tex)
                    };
                    match (o.blur, blur_tex) {
                        (Some(b), Some(bt)) => {
                            bind_tex(gl, p, "u_blur", 2, bt);
                            (rect4(o.rect), rect4(b), 1.0)
                        }
                        _ => (rect4(o.rect), [0.0; 4], 0.0),
                    }
                }
                _ => ([0.0; 4], [0.0; 4], 0.0),
            };
            set4(gl, p, "u_over_rect", or);
            set4(gl, p, "u_blur_rect", br);
            gl.uniform_1_f32(gl.get_uniform_location(p, "u_frost").as_ref(), frost);
            let material = inp.overlay.and_then(|overlay| overlay.material);
            gl.uniform_1_f32(gl.get_uniform_location(p, "u_sat").as_ref(), material.map_or(1.0, |m| m.0));
            // the lift and the adaptation only for a material that has them: `OverlayPlace::material.1` is None for the popover, launcher and
            // notification (BL2495)
            let adapts = material.and_then(|m| m.1);
            gl.uniform_1_f32(gl.get_uniform_location(p, "u_lift").as_ref(), if adapts.is_some() { crate::shell::glass::frost_lift() } else { 0.0 });
            let mode = adapts.map_or(0.0, |dark| if dark { 1.0 } else { 2.0 });
            let (cap, floor, strength) = crate::shell::glass::adapt_params();
            set4(gl, p, "u_adapt", [mode, cap, floor, strength]);
            gl.uniform_1_f32(gl.get_uniform_location(p, "u_noise").as_ref(), inp.overlay.map_or(0.0, |o| o.noise));
            set4(gl, p, "u_clamp", clamp_uniform(inp.overlay.and_then(|o| o.clamp)));
            // BL15: night light gain and brightness uniforms for GPU/CPU parity.
            let g = inp.adjust.gain();
            set3(gl, p, "u_gain", [g[0], g[1], g[2]]);
            gl.uniform_1_f32(
                gl.get_uniform_location(p, "u_brightness").as_ref(),
                inp.adjust.brightness,
            );
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            // SC9 diagnostic: check GL error immediately after the base quad draw.
            // On NVIDIA, a failed shader program link or invalid texture binding
            // causes a silent GL error here, producing a blank GPU frame (only clear colour).
            let draw_err = gl.get_error();
            if draw_err != glow::NO_ERROR {
                tracing::error!(
                    target: "gpu_scene",
                    gl_error = format_args!("{draw_err:#x}"),
                    viewport_w = w,
                    viewport_h = h,
                    "SC9: GL error after base quad draw - GPU frame will be blank"
                );
            }
        }
        self.blit_ai(gl, (w, h), &[], false)?;
        unsafe {
            if let Some(((cx, cy), px, cw, ch)) = inp.cursor {
                upload(gl, &mut self.cursor, px, cw, ch, None)?;
                let p = self.image;
                gl.use_program(Some(p));
                bind_quad(gl, p);
                gl.enable(glow::BLEND);
                gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
                let r = [cx as f32, cy as f32, cw as f32, ch as f32];
                set4(gl, p, "u_rect", r);
                set4(gl, p, "u_img_rect", r);
                set2(gl, p, "u_size", [w as f32, h as f32]);
                bind_tex(gl, p, "u_img", 0, self.cursor.as_ref().unwrap().tex);
                gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
                gl.disable(glow::BLEND);
            }
            gl.finish();
            let err = gl.get_error();
            if err != glow::NO_ERROR {
                bail!("GL error {err:#x}");
            }
        }
        Ok(())
    }
}

/// An offscreen RGBA target (tests, headless measuring) and reading it back.
pub struct OffscreenTarget {
    pub fb: glow::Framebuffer,
    pub tex: glow::Texture,
    pub size: (u32, u32),
}

impl OffscreenTarget {
    pub fn new(gl: &glow::Context, w: u32, h: u32) -> Result<Self> {
        unsafe {
            let tex = gl.create_texture().map_err(|e| anyhow!(e))?;
            gl.bind_texture(glow::TEXTURE_2D, Some(tex));
            // sampled by the blur when the frame is built straight in it: no mipmaps, so nearest
            for (k, v) in [
                (glow::TEXTURE_MIN_FILTER, glow::NEAREST),
                (glow::TEXTURE_MAG_FILTER, glow::NEAREST),
                (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
            ] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, k, v as i32);
            }
            // SC10: a plain RGBA8 target, like the display buffers the compositor draws into (no sRGB conversion on write:
            // the CPU frame it is compared with is plain RGBA too). The internal format is the sized RGBA8 and the
            // `format` argument the unsized RGBA: a sized enum as the format is GL_INVALID_ENUM on Mesa, which left the
            // texture undefined and the target incomplete (0x8cd6), so every CG2 GPU test skipped itself on every
            // software-GL builder (SC9's SRGB8_ALPHA8 internal format and RGBA8 `format` were that bug).
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                super::READBACK_INTERNAL_FORMAT as i32,
                w as i32,
                h as i32,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(None),
            );
            let fb = gl.create_framebuffer().map_err(|e| anyhow!(e))?;
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fb));
            gl.framebuffer_texture_2d(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                Some(tex),
                0,
            );
            let st = gl.check_framebuffer_status(glow::FRAMEBUFFER);
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            if st != glow::FRAMEBUFFER_COMPLETE {
                gl.delete_framebuffer(fb);
                gl.delete_texture(tex);
                bail!("offscreen framebuffer incomplete ({st:#x})");
            }
            Ok(Self {
                fb,
                tex,
                size: (w, h),
            })
        }
    }

    /// The target's pixels, RGBA, row 0 first.
    pub fn read(&self, gl: &glow::Context) -> Vec<u8> {
        let (w, h) = self.size;
        let mut out = vec![0u8; (w * h * 4) as usize];
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.fb));
            gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
            gl.read_pixels(
                0,
                0,
                w as i32,
                h as i32,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelPackData::Slice(Some(&mut out)),
            );
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        }
        out
    }
}

#[cfg(test)]
fn read_fbo(gl: &glow::Context, f: &Fbo) -> Option<(Vec<u8>, (u32, u32))> {
    let (w, h) = f.size;
    let mut out = vec![0u8; (w * h * 4) as usize];
    unsafe {
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(f.fb));
        gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
        gl.read_pixels(
            0,
            0,
            w as i32,
            h as i32,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelPackData::Slice(Some(&mut out)),
        );
        gl.bind_framebuffer(glow::FRAMEBUFFER, None);
    }
    Some((out, (w, h)))
}

fn gpu_poison() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| sankasi_env::var("SANKASI_GPU_POISON").as_deref() == Ok("1"))
}

/// An RGBA texture of `w` x `h` with a framebuffer on it, sampled nearest with clamped edges.
unsafe fn fbo(gl: &glow::Context, w: u32, h: u32) -> Result<Fbo> {
    let tex = gl.create_texture().map_err(|e| anyhow!(e))?;
    gl.bind_texture(glow::TEXTURE_2D, Some(tex));
    for (k, v) in [
        (glow::TEXTURE_MIN_FILTER, glow::NEAREST),
        (glow::TEXTURE_MAG_FILTER, glow::NEAREST),
        (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
        (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
    ] {
        gl.tex_parameter_i32(glow::TEXTURE_2D, k, v as i32);
    }
    gl.tex_image_2d(
        glow::TEXTURE_2D,
        0,
        glow::RGBA as i32,
        w as i32,
        h as i32,
        0,
        glow::RGBA,
        glow::UNSIGNED_BYTE,
        glow::PixelUnpackData::Slice(None),
    );
    let fb = gl.create_framebuffer().map_err(|e| anyhow!(e))?;
    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fb));
    gl.framebuffer_texture_2d(
        glow::FRAMEBUFFER,
        glow::COLOR_ATTACHMENT0,
        glow::TEXTURE_2D,
        Some(tex),
        0,
    );
    let st = gl.check_framebuffer_status(glow::FRAMEBUFFER);
    // BL4417: a fresh texture holds whatever the GPU memory held (other programs' pictures on real hardware, zeros on software GL). With
    // SANKASI_GPU_POISON=1 (tests) it is filled with magenta, so a draw that samples a part no pass has rendered shows.
    if st == glow::FRAMEBUFFER_COMPLETE && gpu_poison() {
        gl.clear_color(1.0, 0.0, 1.0, 1.0);
        gl.clear(glow::COLOR_BUFFER_BIT);
    }
    gl.bind_framebuffer(glow::FRAMEBUFFER, None);
    if st != glow::FRAMEBUFFER_COMPLETE {
        bail!("blur framebuffer incomplete ({st:#x})");
    }
    Ok(Fbo {
        tex,
        fb,
        size: (w, h),
    })
}

fn rect4(r: Rect) -> [f32; 4] {
    [r.x as f32, r.y as f32, r.width as f32, r.height as f32]
}

unsafe fn set4(gl: &glow::Context, p: glow::Program, name: &str, v: [f32; 4]) {
    gl.uniform_4_f32(
        gl.get_uniform_location(p, name).as_ref(),
        v[0],
        v[1],
        v[2],
        v[3],
    );
}

unsafe fn set2(gl: &glow::Context, p: glow::Program, name: &str, v: [f32; 2]) {
    gl.uniform_2_f32(gl.get_uniform_location(p, name).as_ref(), v[0], v[1]);
}

// BL15: set a vec3 uniform for night light per-channel gain.
unsafe fn set3(gl: &glow::Context, p: glow::Program, name: &str, v: [f32; 3]) {
    gl.uniform_3_f32(
        gl.get_uniform_location(p, name).as_ref(),
        v[0],
        v[1],
        v[2],
    );
}

unsafe fn bind_tex(gl: &glow::Context, p: glow::Program, name: &str, unit: u32, t: glow::Texture) {
    gl.active_texture(glow::TEXTURE0 + unit);
    gl.bind_texture(glow::TEXTURE_2D, Some(t));
    gl.uniform_1_i32(gl.get_uniform_location(p, name).as_ref(), unit as i32);
}

unsafe fn bind_quad(gl: &glow::Context, p: glow::Program) {
    if let Some(loc) = gl.get_attrib_location(p, "a_pos") {
        gl.enable_vertex_attrib_array(loc);
        gl.vertex_attrib_pointer_f32(loc, 2, glow::FLOAT, false, 8, 0);
    }
}

/// Upload RGBA `px` (`w` x `h`) into `slot`, (re)making the texture when the size changes; `rows` limits the upload to
/// rows y0..y1 of an unchanged size.
fn upload(
    gl: &glow::Context,
    slot: &mut Option<Tex>,
    px: &[u8],
    w: u32,
    h: u32,
    rows: Option<(u32, u32)>,
) -> Result<()> {
    if px.len() < (w * h * 4) as usize || w == 0 || h == 0 {
        bail!("texture data {}x{} short ({} bytes)", w, h, px.len());
    }
    unsafe {
        gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
        match slot {
            Some(t) if t.size == (w, h) => {
                gl.bind_texture(glow::TEXTURE_2D, Some(t.tex));
                let (y0, y1) = rows.map_or((0, h), |(a, b)| (a.min(h), b.min(h)));
                if y1 > y0 {
                    let s = (y0 * w * 4) as usize;
                    let e = (y1 * w * 4) as usize;
                    gl.tex_sub_image_2d(
                        glow::TEXTURE_2D,
                        0,
                        0,
                        y0 as i32,
                        w as i32,
                        (y1 - y0) as i32,
                        glow::RGBA,
                        glow::UNSIGNED_BYTE,
                        glow::PixelUnpackData::Slice(Some(&px[s..e])),
                    );
                }
            }
            _ => {
                if let Some(old) = slot.take() {
                    gl.delete_texture(old.tex);
                }
                let tex = gl.create_texture().map_err(|e| anyhow!(e))?;
                gl.bind_texture(glow::TEXTURE_2D, Some(tex));
                for (k, v) in [
                    (glow::TEXTURE_MIN_FILTER, glow::NEAREST),
                    (glow::TEXTURE_MAG_FILTER, glow::NEAREST),
                    (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                    (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
                ] {
                    gl.tex_parameter_i32(glow::TEXTURE_2D, k, v as i32);
                }
                gl.tex_image_2d(
                    glow::TEXTURE_2D,
                    0,
                    glow::RGBA as i32,
                    w as i32,
                    h as i32,
                    0,
                    glow::RGBA,
                    glow::UNSIGNED_BYTE,
                    glow::PixelUnpackData::Slice(Some(&px[..(w * h * 4) as usize])),
                );
                *slot = Some(Tex { tex, size: (w, h) });
            }
        }
    }
    Ok(())
}

/// BL1550: the window corner of the CPU reference (`shell::corner_coverage`) as a GLSL function, in every fragment shader that cuts a
/// window's corner: the norm of the distance past the straight edges is a circle's up to `CORNER_SMALL_PX` and the superellipse of
/// exponent `CORNER_EXPONENT` above it.
fn glsl_corner() -> String {
    format!(
        "precision highp float;\n#define CORNER_SMALL {:.1}\n#define CORNER_EXP {:.1}\nfloat corner_norm(vec2 m, float r) {{\n    if (r <= CORNER_SMALL) {{\n        return length(m);\n    }}\n    return pow(pow(m.x, CORNER_EXP) + pow(m.y, CORNER_EXP), 1.0 / CORNER_EXP);\n}}\n",
        crate::shell::CORNER_SMALL_PX,
        crate::shell::CORNER_EXPONENT
    )
}

unsafe fn program(gl: &glow::Context, vs: &str, fs: &str) -> Result<glow::Program> {
    // Use exactly the CPU frost endpoints in both glass shaders.
    let fs = format!("#define FROST_ALPHA_LOW {}.0\n#define FROST_ALPHA_FULL {}.0\n{}{}",
        crate::shell::glass::FROST_ALPHA_LOW, crate::shell::glass::FROST_ALPHA_FULL, glsl_corner(), fs);
    let p = gl.create_program().map_err(|e| anyhow!(e))?;
    let mut shaders = vec![];
    for (kind, src) in [(glow::VERTEX_SHADER, vs), (glow::FRAGMENT_SHADER, fs.as_str())] {
        let s = gl.create_shader(kind).map_err(|e| anyhow!(e))?;
        gl.shader_source(s, src);
        gl.compile_shader(s);
        if !gl.get_shader_compile_status(s) {
            bail!("shader: {}", gl.get_shader_info_log(s));
        }
        gl.attach_shader(p, s);
        shaders.push(s);
    }
    gl.bind_attrib_location(p, 0, "a_pos");
    gl.link_program(p);
    if !gl.get_program_link_status(p) {
        bail!("program: {}", gl.get_program_info_log(p));
    }
    for s in shaders {
        gl.detach_shader(p, s);
        gl.delete_shader(s);
    }
    Ok(p)
}

/// Clip the draws to `part` (pixels of the target, whose row 0 is GL's window y 0), or lift the clip.
unsafe fn apply_scissor(gl: &glow::Context, part: Option<Rect>) {
    match part {
        Some(r) => {
            gl.enable(glow::SCISSOR_TEST);
            gl.scissor(r.x, r.y, r.width as i32, r.height as i32);
        }
        None => gl.disable(glow::SCISSOR_TEST),
    }
}

#[cfg(test)]
mod shader_audit {
    use super::*;

    /// The uniforms a fragment shader declares and its program keeps active. A uniform the source declares and uses but the
    /// compiled program lacks means the driver's optimiser dropped code that reads it (Mesa did that to FS_SHADOW_PROF's
    /// profile arithmetic: the program drew nothing and no error was reported).
    fn declared(src: &str) -> Vec<String> {
        src.lines()
            .filter_map(|l| {
                let l = l.trim();
                let rest = l.strip_prefix("uniform ")?;
                let name = rest.split(|c: char| c == ';' || c == '[').next()?.split_whitespace().last()?;
                Some(name.to_string())
            })
            .collect()
    }

    #[test]
    #[serial_test::serial(gpu)]
    fn every_fragment_shader_keeps_the_uniforms_it_declares() {
        use glow::HasContext;
        let Ok(ctx) = crate::gpu::GlContext::new(None) else {
            eprintln!("no EGL here");
            return;
        };
        let gl = &ctx.gl;
        let mut lost = Vec::new();
        for (name, fs) in [
            ("FS_COMPOSE", FS_COMPOSE),
            ("FS_IMAGE", FS_IMAGE),
            ("FS_AREA", FS_AREA),
            ("FS_ROUNDED", FS_ROUNDED),
            ("FS_DOWN", FS_DOWN),
            ("FS_BOX", FS_BOX),
            ("FS_SHADOW", FS_SHADOW),
            ("FS_SHADOW_PROF", FS_SHADOW_PROF),
            ("FS_GLASS", FS_GLASS),
            ("FS_VIB", FS_VIB),
            ("FS_ACRYLIC", FS_ACRYLIC),
        ] {
            let p = unsafe { program(gl, VS, fs) }.unwrap_or_else(|e| panic!("{name}: {e}"));
            let n = unsafe { gl.get_active_uniforms(p) };
            let active: Vec<String> = (0..n)
                .filter_map(|i| unsafe { gl.get_active_uniform(p, i) }.map(|u| u.name.trim_end_matches("[0]").to_string()))
                .collect();
            for d in declared(fs) {
                if !active.iter().any(|a| *a == d) {
                    lost.push(format!("{name}: {d}"));
                }
            }
        }
        // FS_SHADOW's u_n is read in a loop bound only; report what is lost so a dropped tail is seen, and none may be
        assert!(lost.is_empty(), "uniforms declared but not active in the compiled program: {lost:?}");
    }
}
