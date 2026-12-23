import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';

export default defineConfig({
  integrations: [
    starlight({
      title: 'Divyr Docs',
      description:
        'Documentación oficial en español de Divyr v0.6.0 — motor 2D, 2.5D y 3D estilo DIV Games Studio en Python (Raylib) y estudio nativo Divyr Studio en Rust.',
      defaultLocale: 'root',
      locales: {
        root: {
          label: 'Español',
          lang: 'es',
        },
      },
      logo: {
        src: './src/assets/logo.svg',
        alt: 'Divyr Studio',
      },
      favicon: '/favicon.svg',
      head: [
        {
          tag: 'meta',
          attrs: {
            name: 'color-scheme',
            content: 'light dark',
          },
        },
      ],
      customCss: ['./src/styles/divyr.css'],
      tableOfContents: {
        minHeadingLevel: 2,
        maxHeadingLevel: 3,
      },
      sidebar: [
        {
          label: 'Inicio',
          items: [
            { label: 'Bienvenida', link: '/' },
          ],
        },
        {
          label: 'Primeros Pasos',
          items: [
            { label: 'Instalación y Primer Proyecto', slug: 'guia/primeros-pasos' },
            { label: 'Recorrido por Divyr Studio (IDE)', slug: 'guia/ide-divyr-studio' },
          ],
        },
        {
          label: 'Tutoriales Extensos',
          items: [
            { label: 'FPGs, Sprites y Puntos de Control', slug: 'tutoriales/fpg-y-sprites' },
            { label: 'Personajes, Animaciones y Máquina de Estados', slug: 'tutoriales/personajes-y-maquina-de-estados' },
            { label: 'Crear UIs con .dui y .dcss (UI Toolkit)', slug: 'tutoriales/crear-uis-dui-dcss' },
            { label: 'Tilemaps, Audio SFX y Exportación', slug: 'tutoriales/juego-completo-y-exportacion' },
            { label: 'Plataformas 2.5D (Escenario 3D + Sprites 2D)', slug: 'tutoriales/plataformas-25d' },
            { label: 'Juegos 3D con Process3D, Luces y .glb', slug: 'tutoriales/juegos-3d-raylib' },
            { label: 'VFX, Shaders, Iluminación 2D/3D y Físicas', slug: 'tutoriales/vfx-shaders-y-fisicas' },
          ],
        },
        {
          label: 'Referencia',
          items: [
            { label: 'Procesos, Señales, Z-Order y CLI', slug: 'referencia/arquitectura-y-cli' },
            { label: 'API 3D, Escenas .scene.json e IPC v1.3', slug: 'referencia/api-3d-e-ipc' },
          ],
        },
      ],
    }),
  ],
});
