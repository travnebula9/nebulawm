//_DEFINES
precision highp float;
varying vec2 v_coords;
uniform sampler2D tex;
uniform float alpha;

uniform vec2 u_uv_scale;
uniform vec2 u_uv_offset;
uniform vec3 u_bg_color;

void main() {
    vec2 uv = v_coords * u_uv_scale + u_uv_offset;
    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0) {
        gl_FragColor = vec4(u_bg_color, 1.0) * alpha;
        return;
    }
    vec4 color = texture2D(tex, uv);
    #ifdef NO_ALPHA
    color = vec4(color.rgb, 1.0);
    #endif
    vec3 rgb = mix(u_bg_color, color.rgb, color.a);
    gl_FragColor = vec4(rgb, 1.0) * alpha;
}
