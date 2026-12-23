#version 330

in vec2 fragTexCoord;
in vec4 fragColor;

uniform sampler2D texture0;
uniform float intensity;
uniform float softness;

out vec4 finalColor;

void main()
{
    vec4 base = texture(texture0, fragTexCoord);
    float str = intensity > 0.0 ? intensity : 0.45;
    float soft = softness > 0.0 ? softness : 0.45;

    vec2 centered = fragTexCoord - vec2(0.5);
    float dist = length(centered);
    float vig = smoothstep(0.75, max(0.05, 0.75 - soft), dist);
    vec3 rgb = mix(base.rgb * (1.0 - str), base.rgb, vig);
    finalColor = vec4(rgb, base.a);
}
