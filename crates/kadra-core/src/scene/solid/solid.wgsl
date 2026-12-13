// Volumes éclairés : Blinn-Phong, plus un reflet simulé pour le métal. Les couleurs sont
// celles du dessin à plat : une face tournée vers la caméra garde exactement les siennes.

struct Item {
    clip: mat4x4f,
    model: mat4x4f,
    eye: vec4f,
    light: vec4f,
    color: vec4f,

    // ambiance, diffusion, reflet, finesse du reflet
    finish: vec4f,

    // métal, opacité, part de l'image, sens de l'image (1 à l'endroit, -1 au dos)
    extra: vec4f,

    // taille de l'image pour une unité de dessin
    span: vec4f,
}

@group(0) @binding(0) var<uniform> item: Item;
@group(1) @binding(0) var picture: texture_2d<f32>;
@group(1) @binding(1) var smoothed: sampler;

struct Seen {
    @builtin(position) position: vec4f,
    @location(0) world: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
}

@vertex
fn place(@location(0) position: vec3f, @location(1) normal: vec3f) -> Seen {
    let world = item.model * vec4f(position, 1.0);

    var seen: Seen;
    seen.position = item.clip * world;
    seen.world = world.xyz;
    seen.normal = (item.model * vec4f(normal, 0.0)).xyz;
    seen.uv = vec2f(0.5) + position.xy * vec2f(item.extra.w, 1.0) * item.span.xy;
    return seen;
}

@fragment
fn paint(seen: Seen) -> @location(0) vec4f {
    let image = textureSample(picture, smoothed, seen.uv) * item.extra.z;
    var base = image.rgb + item.color.rgb * (1.0 - image.a);

    let normal = normalize(seen.normal);
    let view = normalize(item.eye.xyz - seen.world);
    let light = item.light.xyz;

    // Un métal renvoie ce qui l'entoure : des bandes claires et sombres qui glissent.
    let mirror = reflect(-view, normal);
    let bands = 0.5 + 0.5 * sin(mirror.y * 4.5 + mirror.x * 3.0 + 0.6);
    let metal = item.extra.x;
    base *= mix(1.0, 0.78 + 0.4 * bands, metal);

    let lit = item.finish.x + item.finish.y * max(dot(normal, light), 0.0);
    let half_way = normalize(light + view);
    let gloss = item.finish.z * pow(max(dot(normal, half_way), 0.0), item.finish.w);
    let color = base * lit + gloss * mix(vec3f(1.0), base + 0.25, metal);

    let alpha = item.extra.y;
    return vec4f(clamp(color, vec3f(0.0), vec3f(1.0)) * alpha, alpha);
}

// Silhouette, pour les ombres.
@fragment
fn shade() -> @location(0) vec4f {
    return vec4f(0.0, 0.0, 0.0, item.extra.y);
}
