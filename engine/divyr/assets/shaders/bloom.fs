#version 330

in vec2 fragTexCoord;
in vec4 fragColor;

uniform sampler2D texture0;
uniform vec2 resolution;
uniform float intensity;
uniform float threshold;

out vec4 finalColor;

void main()
{
    vec2 res = max(resolution, vec2(1.0));
    vec2 texel = 1.0 / res;
    vec4 base = texture(texture0, fragTexCoord);
    float thresh = threshold > 0.0 ? threshold : 0.65;
    float strength = intensity > 0.0 ? intensity : 0.55;

    vec3 glow = vec3(0.0);
    float weightSum = 0.0;
    for (int x = -2; x <= 2; x++) {
        for (int y = -2; y <= 2; y++) {
            float w = 1.0 / (1.0 + float(x * x + y * y));
            vec3 s = texture(texture0, fragTexCoord + vec2(float(x), float(y)) * texel * 2.0).rgb;
            float luma = dot(s, vec3(0.2126, 0.7152, 0.0722));
            glow += max(s - vec3(thresh), vec3(0.0)) * step(thresh, luma) * w;
            weightSum += w;
        }
    }
    glow /= max(weightSum, 0.001);
    finalColor = vec4(base.rgb + glow * strength * 2.0, base.a);
}
