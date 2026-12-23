#version 330

in vec2 fragTexCoord;
in vec4 fragColor;

uniform sampler2D texture0;
uniform vec2 resolution;
uniform float focusY;
uniform float blurAmount;

out vec4 finalColor;

void main()
{
    vec2 texel = 1.0 / max(resolution, vec2(1.0));
    float fy = focusY > 0.0 ? focusY : 0.5;
    float amt = blurAmount > 0.0 ? blurAmount : 1.5;

    float dist = abs(fragTexCoord.y - fy);
    float radius = smoothstep(0.18, 0.5, dist) * amt;
    if (radius < 0.05) {
        finalColor = texture(texture0, fragTexCoord);
        return;
    }

    vec4 acc = vec4(0.0);
    acc += texture(texture0, fragTexCoord + vec2(-radius, -radius) * texel);
    acc += texture(texture0, fragTexCoord + vec2( radius, -radius) * texel);
    acc += texture(texture0, fragTexCoord + vec2(-radius,  radius) * texel);
    acc += texture(texture0, fragTexCoord + vec2( radius,  radius) * texel);
    acc += texture(texture0, fragTexCoord) * 2.0;
    finalColor = acc / 6.0;
}
