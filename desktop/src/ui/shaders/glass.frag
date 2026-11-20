#version 440
// Painel de vidro do omapasswd (veja openspec/changes/liquid-glass-ui/design.md).
// O Hyprland desfoca o que está atrás da janela; este shader pinta por cima a
// tinta em degradê, o contorno de 1 px, a linha de luz no topo, o brilho que
// cai do topo, a borda especular (luz de cima à esquerda) e o granulado.
// Adaptado do pill.frag do omarchy-launcher. Compilado por desktop/bin/shaders.

layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    vec2 itemSize;     // tamanho do painel em px
    float radius;      // raio dos cantos em px
    vec4 topColor;     // tinta no topo (rgb + alfa, sem pré-multiplicar)
    vec4 bottomColor;  // tinta na base
    vec4 lineColor;    // contorno de 1 px (rgb + alfa)
    vec4 lightColor;   // cor da luz: linha do topo, brilho e borda especular
    float highlight;   // força da linha de luz no topo
    float sheen;       // força do brilho que cai do topo até a metade
    float rim;         // força da borda especular
    float grain;       // força do granulado
};

float sdRoundRect(vec2 p, vec2 halfSize, float r) {
    vec2 q = abs(p) - halfSize + r;
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
}

void main() {
    vec2 halfSize = itemSize * 0.5;
    vec2 p = qt_TexCoord0 * itemSize - halfSize;
    float r = min(radius, min(halfSize.x, halfSize.y));
    float d = sdRoundRect(p, halfSize, r); // < 0 dentro
    float inside = clamp(0.5 - d, 0.0, 1.0);

    vec4 tint = mix(topColor, bottomColor, clamp(qt_TexCoord0.y, 0.0, 1.0));
    vec3 col = tint.rgb;
    float a = tint.a;

    // Brilho: luz entrando pelo topo, some na metade do painel.
    float fromTop = p.y + halfSize.y;
    float s = sheen * (1.0 - smoothstep(0.0, itemSize.y * 0.45, fromTop));
    col = mix(col, lightColor.rgb, s);
    a = mix(a, 1.0, s * lightColor.a);

    // Contorno: o pixel mais externo da forma.
    float edge = clamp(1.0 - abs(d + 0.5), 0.0, 1.0);
    col = mix(col, lineColor.rgb, lineColor.a * edge);
    a = mix(a, 1.0, lineColor.a * edge);

    // Linha de luz um pixel abaixo do topo, sumindo nos cantos.
    float line = clamp(1.0 - abs(fromTop - 1.5), 0.0, 1.0);
    float span = smoothstep(halfSize.x, halfSize.x - r * 1.2, abs(p.x));
    float hl = highlight * line * span * lightColor.a;
    col = mix(col, lightColor.rgb, hl);
    a = mix(a, 1.0, hl);

    // Borda especular: fina e forte onde a luz (de cima à esquerda) bate,
    // mais fraca do lado oposto.
    const float e = 1.0;
    vec2 n = vec2(sdRoundRect(p + vec2(e, 0.0), halfSize, r) - sdRoundRect(p - vec2(e, 0.0), halfSize, r),
                  sdRoundRect(p + vec2(0.0, e), halfSize, r) - sdRoundRect(p - vec2(0.0, e), halfSize, r));
    n = n / max(length(n), 1e-4);
    vec2 lightDir = normalize(vec2(-0.55, -0.85));
    float facing = max(dot(n, lightDir), 0.0);
    float back = max(dot(n, -lightDir), 0.0);
    float hair = smoothstep(2.2, 0.0, -d);
    float spec = rim * hair * (0.85 * pow(facing, 1.5) + 0.35 * pow(back, 2.0)) * lightColor.a;
    col = mix(col, lightColor.rgb, clamp(spec, 0.0, 1.0));
    a = mix(a, 1.0, clamp(spec, 0.0, 1.0));

    // Granulado preso à tela, para não andar durante animações.
    float noise = fract(sin(dot(floor(gl_FragCoord.xy), vec2(12.9898, 78.233))) * 43758.5453);
    col += (noise - 0.5) * grain;

    a *= inside;
    fragColor = vec4(col * a, a) * qt_Opacity;
}
