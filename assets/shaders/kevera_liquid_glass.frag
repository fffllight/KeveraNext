#version 320 es
// Copyright 2025 Kyant
// Licensed under the Apache License, Version 2.0.
//
// Rounded-rectangle SDF and edge-refraction math are adapted from
// Kyant0/AndroidLiquidGlass. Kevera changes the shader pipeline, sampling,
// dispersion, tint/vibrancy and highlight composition for Flutter/Impeller.
// The interaction-dependent opposing inner edge is adapted from the
// Highlight/InnerShadow composition used by LiquidBottomTabs.

#include <flutter/runtime_effect.glsl>

// ImageFilter.shader requires size first and the filter input as the first
// sampler. Flutter fills both bindings at render time.
uniform vec2 u_size;
uniform sampler2D u_texture;

// top-left, top-right, bottom-right, bottom-left
uniform vec4 u_corner_radii;
uniform float u_refraction_height;
uniform float u_refraction_amount;
uniform float u_depth_effect;
uniform float u_dispersion;
uniform vec4 u_tint;
uniform float u_saturation;
uniform float u_highlight_angle;
uniform float u_highlight_alpha;
uniform float u_highlight_width;
uniform float u_inner_shadow_alpha;

out vec4 frag_color;

float sd_rounded_rect(vec2 coord, vec2 half_size, float radius) {
  vec2 corner = abs(coord) - (half_size - vec2(radius));
  float outside = length(max(corner, 0.0)) - radius;
  float inside = min(max(corner.x, corner.y), 0.0);
  return outside + inside;
}

float radius_at(vec2 coord) {
  if (coord.x < 0.0) {
    return coord.y < 0.0 ? u_corner_radii.x : u_corner_radii.w;
  }
  return coord.y < 0.0 ? u_corner_radii.y : u_corner_radii.z;
}

vec2 grad_sd_rounded_rect(vec2 coord, vec2 half_size, float radius) {
  vec2 corner = abs(coord) - (half_size - vec2(radius));
  if (corner.x >= 0.0 || corner.y >= 0.0) {
    vec2 corner_normal = max(corner, 0.0);
    float magnitude = length(corner_normal);
    if (magnitude > 0.0001) {
      return sign(coord) * corner_normal / magnitude;
    }
  }
  float grad_x = step(corner.y, corner.x);
  return sign(coord) * vec2(grad_x, 1.0 - grad_x);
}

vec2 safe_normalize(vec2 value) {
  float magnitude = length(value);
  return magnitude > 0.0001 ? value / magnitude : vec2(0.0, -1.0);
}

vec2 sample_uv(vec2 pixel_coord) {
  return clamp(pixel_coord / u_size, vec2(0.0), vec2(1.0));
}

vec4 sample_backdrop(vec2 pixel_coord) {
  return texture(u_texture, sample_uv(pixel_coord));
}

void main() {
  vec2 uv = FlutterFragCoord().xy / u_size;
#ifdef IMPELLER_TARGET_OPENGLES
  uv.y = 1.0 - uv.y;
#endif
  vec2 coord = uv * u_size;
  vec2 half_size = u_size * 0.5;
  vec2 centered = coord - half_size;
  float radius = min(radius_at(centered), min(half_size.x, half_size.y));
  float sd = sd_rounded_rect(centered, half_size, radius);

  float edge_height = max(u_refraction_height, 0.001);
  float inside_distance = max(-sd, 0.0);
  float edge_progress = clamp(1.0 - inside_distance / edge_height, 0.0, 1.0);
  float lens_curve = 1.0 - sqrt(max(0.0, 1.0 - edge_progress * edge_progress));

  float grad_radius = min(radius * 1.5, min(half_size.x, half_size.y));
  vec2 surface_normal = grad_sd_rounded_rect(centered, half_size, grad_radius);
  vec2 depth_direction = safe_normalize(centered);
  vec2 lens_normal = safe_normalize(
    surface_normal + depth_direction * u_depth_effect
  );
  vec2 refracted_coord = coord - lens_normal * lens_curve * u_refraction_amount;

  float dispersion_amount = lens_curve * u_dispersion;
  vec2 dispersed = lens_normal * dispersion_amount;
  vec4 base = sample_backdrop(refracted_coord);
  if (dispersion_amount > 0.001) {
    vec4 red_sample = sample_backdrop(refracted_coord - dispersed);
    vec4 blue_sample = sample_backdrop(refracted_coord + dispersed);
    base = vec4(red_sample.r, base.g, blue_sample.b, base.a);
  }

  float luminance = dot(base.rgb, vec3(0.2126, 0.7152, 0.0722));
  vec3 vibrant = mix(vec3(luminance), base.rgb, u_saturation);
  vec3 tinted = mix(vibrant, u_tint.rgb, u_tint.a);

  vec2 light = vec2(cos(u_highlight_angle), sin(u_highlight_angle));
  float directional = max(dot(surface_normal, light), 0.0);
  float highlight_band = 1.0 - smoothstep(
    0.0,
    max(u_highlight_width, 0.001),
    inside_distance
  );
  float highlight = pow(directional, 1.7) * highlight_band * u_highlight_alpha;
  tinted = mix(tinted, vec3(1.0), clamp(highlight, 0.0, 1.0));

  float opposing = max(dot(surface_normal, -light), 0.0);
  float inner_shadow =
    pow(opposing, 1.7) * highlight_band * u_inner_shadow_alpha;
  tinted *= 1.0 - clamp(inner_shadow, 0.0, 0.35);

  frag_color = vec4(tinted, base.a);
}
