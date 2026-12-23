#version 330

in vec2 fragTexCoord;
in vec4 fragColor;

uniform sampler2D texture0;
uniform vec2 resolution;
uniform float intensity;

out vec4 finalColor;

void main()
{
    vec2 res = max(resolution, vec2(1.0));
    float str = intensity > 0.0 ? intensity : 2.0;
    vec2 dir = (fragTexCoord - vec2(0.5)) * (str / res.x) * 2.0;

    float r = texture(texture0, fragTexCoord + dir).r;
    float g = texture(texture0, fragTexCoord).g;
    float b = texture(texture0, fragTexCoord - dir).b;
    float a = texture(texture0, fragTexCoord).a;
    finalColor = vec4(r, g, b, a);
}
