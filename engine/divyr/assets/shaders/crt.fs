#version 330

in vec2 fragTexCoord;
in vec4 fragColor;

uniform sampler2D texture0;
uniform vec2 resolution;
uniform float intensity;
uniform float curvature;
uniform float scanlines;

out vec4 finalColor;

void main()
{
    float curve = curvature > 0.0 ? curvature : 0.12;
    float scan = scanlines > 0.0 ? scanlines : 0.18;
    float str = intensity > 0.0 ? intensity : 1.0;

    vec2 uv = fragTexCoord * 2.0 - 1.0;
    vec2 offset = uv.yx / max(1.0 / max(curve, 0.001), 1.0);
    uv = uv + uv * offset * offset;
    uv = uv * 0.5 + 0.5;

    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0) {
        finalColor = vec4(0.0, 0.0, 0.0, 1.0);
        return;
    }

    vec4 base = texture(texture0, uv);
    float resY = max(resolution.y, 180.0);
    float line = sin(uv.y * resY * 3.14159265) * 0.5 + 0.5;
    float mask = mix(1.0, 1.0 - scan * (1.0 - line), str);
    float vig = 1.0 - dot((uv - 0.5) * 1.15, (uv - 0.5) * 1.15) * 0.35 * str;
    finalColor = vec4(base.rgb * mask * vig, base.a);
}
