//! Analytical Cook-Torrance GGX PBR shaders (`GLSL ES 3.00`, `<= 5_120 B` combined).

/// Hard byte ceiling for combined vertex and fragment GLSL sources.
pub const GLSL_MAX_BYTES: usize = 5_120;

/// WebGL2 vertex shader source (`GLSL ES 3.00`).
pub const VS_SRC: &str = r#"#version 300 es
precision highp float;
layout(location=0) in vec3 aPos;
layout(location=1) in vec3 aNrm;
uniform mat4 uVP;
uniform mat4 uModel;
out vec3 vPos;
out vec3 vNrm;
void main(){
  vec4 w = uModel * vec4(aPos, 1.0);
  vPos = w.xyz;
  vNrm = mat3(uModel) * aNrm;
  gl_Position = uVP * w;
}
"#;

/// WebGL2 fragment shader source (`GLSL ES 3.00`) tinted for Shulni emerald obsidian (`#071A13`).
pub const FS_SRC: &str = r#"#version 300 es
precision highp float;
in vec3 vPos;
in vec3 vNrm;
uniform vec3 uEye;
uniform vec4 uColor;
uniform vec4 uMat;
uniform float uTime;
uniform float uRipple;
out vec4 fragColor;
float ggx(float nh, float r){
  float a = max(0.05, r * r);
  float a2 = a * a;
  float d = nh * nh * (a2 - 1.0) + 1.0;
  return a2 / max(3.14159 * d * d, 0.0001);
}
void main(){
  vec3 N = normalize(vNrm);
  vec3 V = normalize(uEye - vPos);
  vec3 L = normalize(vec3(0.42, 0.80, 0.44));
  vec3 H = normalize(V + L);
  float ndl = max(dot(N, L), 0.0);
  float ndv = max(dot(N, V), 0.0);
  float ndh = max(dot(N, H), 0.0);
  float metal = uMat.x;
  float rough = uMat.y;
  float em = uMat.z;
  float fl = uMat.w;
  vec3 F0 = mix(vec3(0.04), uColor.rgb, metal);
  vec3 F = F0 + (1.0 - F0) * pow(1.0 - ndv, 5.0);
  vec3 spec = ggx(ndh, rough) * F * ndl * 0.68;
  vec3 diff = uColor.rgb * (1.0 - metal) * (0.20 + 0.80 * ndl);
  float rim = pow(1.0 - ndv, 3.0);
  vec3 rimCol = vec3(0.06, 0.73, 0.51) * rim * 0.58;
  float pulse = 0.0;
  if (uRipple > 0.01) {
    float d = abs(length(vPos.xy) - (uRipple * 3.0));
    pulse = smoothstep(0.45, 0.0, d) * (1.0 - uRipple) * 0.45;
  }
  vec3 col = diff + spec + rimCol + uColor.rgb * (em + fl * 0.25 + pulse * 0.25);
  float dist = length(uEye - vPos);
  float fog = clamp((dist - 10.0) / 36.0, 0.0, 1.0);
  vec3 fogCol = vec3(0.027, 0.102, 0.075);
  col = mix(col, fogCol, fog);
  col = col / (col + vec3(1.0));
  fragColor = vec4(pow(max(col, vec3(0.0)), vec3(0.4545)), uColor.a);
}
"#;
