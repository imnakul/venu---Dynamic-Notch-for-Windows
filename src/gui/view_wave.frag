in vec2 uv;
out vec4 color;
uniform sampler2D before;
uniform sampler2D afterView;
uniform vec2 sweep; // elapsed fraction, horizontal direction (zero for reduced motion)
uniform vec3 accent;

void main() {
    float t = sweep.x;
    float dir = sweep.y;
    float eased = smoothstep(0.0, 1.0, t);
    if (dir == 0.0) {
        color = mix(texture(before, uv), texture(afterView, uv), eased);
        return;
    }

    // Mirror the whole displacement field, including the trailing colour.
    float x = 0.5 + dir * (uv.x - 0.5);
    float y = uv.y;
    float energy = 4.0 * t * (1.0 - t);
    float bend = 0.065 * sin(5.2*y + 3.4*t) + 0.022 * sin(10.0*y - 4.7*t);
    float front = mix(-0.09, 1.09, mix(t, eased, 0.65)) + energy * bend;
    float d = x - front;
    if (abs(d) >= 0.18) {
        color = d < 0.0 ? texture(afterView, uv) : texture(before, uv);
        return;
    }

    // Stretch only the moving band. Damp displacement at the window edges
    // so that text and the preview never smear out into the frame.
    float envelope = energy * (1.0 - smoothstep(0.0, 0.18, abs(d)));
    vec2 edges = smoothstep(vec2(0.0), vec2(0.09), min(uv, 1.0-uv));
    vec2 pull = envelope * edges * vec2(dir * 0.052, 0.017 * cos(5.2*y + 3.4*t));
    float reveal = 1.0 - smoothstep(-0.042, 0.042, d);
    vec4 base = mix(texture(before, uv - pull), texture(afterView, uv + pull * 0.7), reveal);

    float rim = 1.0 - smoothstep(0.0, 0.027, abs(d));
    float trail = 1.0 - smoothstep(0.0, 0.047, abs(d + 0.043 + bend*0.18));
    vec3 tint = mix(accent, mix(accent.gbr, vec3(1.0), 0.28), 0.65*trail);
    float light = envelope * (0.13 + 0.43*rim + 0.23*trail);
    color = vec4(mix(base.rgb, tint * base.a, light), base.a);
}
