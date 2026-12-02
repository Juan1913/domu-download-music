# Domu

Buscador de discos con **enlaces que funcionan**. Rastrea blogs, la web y
torrents, comprueba cada enlace contra su propio servidor y muestra solo lo que
se puede descargar ahora mismo, separado en **Lossless (FLAC)** y **MP3**. Las
descargas se hacen desde la app, a una carpeta fuera del programa.

- `backend/`: Rust (axum, tokio, reqwest, librqbit)
- `frontend/`: Svelte 5, Vite y TypeScript
- `searxng/`: metabuscador local (Docker), opcional pero recomendado

## Arranque

Primera vez:

```bash
cp backend/.env.example backend/.env
cp searxng/settings.example.yml searxng/settings.yml   # pon una secret_key aleatoria
(cd searxng && docker compose up -d)                   # buscador web en :8888
(cd frontend && npm install && npm run build)
(cd backend && cargo run --release)                    # http://localhost:8787
```

Las siguientes veces basta con `cd backend && cargo run --release`.

Para desarrollar, `./dev.sh` levanta el backend y el frontend con recarga en
caliente en http://localhost:5173.

## Cómo funciona

1. **Descubrimiento.** Consultas a SearXNG (o a Brave), más el buscador interno
   de cada blog de Blogger que aparece en los resultados (no hay ninguna lista
   fija: los blogs que aportan enlaces se recuerdan en `backend/data/blogs.txt`
   y se reutilizan en búsquedas futuras). Con la
   **búsqueda profunda** se trae además la discografía de MusicBrainz y se busca
   disco por disco, en la web y en torrents.
2. **Extracción.** Enlaces de MEGA (formatos nuevo y antiguo, archivos y
   carpetas), MediaFire, Google Drive (archivos y carpetas), Pixeldrain,
   Internet Archive y magnets. En paralelo se buscan torrents y los ítems del
   [Internet Archive](https://archive.org) acreditados al artista: legales, a
   menudo en FLAC, y cada formato del ítem (FLAC, MP3) se ofrece por separado. El título del disco sale del texto
   que rodea al enlace. En posts que no tratan del grupo (recopilatorios,
   versiones) solo cuentan los enlaces cuya etiqueta nombra al grupo.
3. **Verificación.** Nada se muestra sin comprobarlo:
   - **MEGA**: la API tiene que emitir una URL de descarga y la clave tiene que
     descifrar el nombre del archivo.
   - **MediaFire**: la API **y** la página de descarga. Los archivos retirados
     por copyright siguen como `ready` en la API, pero la página redirige a
     `error.php`.
   - **Pixeldrain**: su API de información.
   - **Google Drive**: se pide el primer byte del archivo, que solo se sirve
     si es público y no superó su cuota diaria. En las carpetas se lista su
     contenido (con subcarpetas) y se prueba un archivo de verdad.
   - **Internet Archive**: los metadatos del ítem; se descartan los de solo
     préstamo.
   - **Torrents**: los recuentos de semillas de índices y trackers no son
     fiables (entradas antiguas, e incluso uno mismo tras anunciarse). Domu pide
     los pares a trackers públicos, descarta su propia IP y hace el handshake de
     BitTorrent. Solo muestra el torrent si algún par confirma que lo tiene
     completo.
4. **Calidad.** Se leen los primeros 128 KB de cada archivo (descifrados si son
   de MEGA): los nombres dentro de un ZIP o RAR y, si el audio es accesible, la
   cabecera real (bitrate y CBR/VBR del MP3, bits y frecuencia del FLAC). «Ver
   kbps» extrae el primer tema de un RAR comprimido, y «Ver contenido» pide la
   lista de archivos de un torrent sin descargarlo. La interfaz indica de dónde
   sale cada calidad: verificada, según el nombre, estimada por tamaño…

## Géneros

La sección **Géneros** explora una escena con la clasificación de
[Discogs](https://www.discogs.com/), la de los coleccionistas. Esa taxonomía
distingue lo que una búsqueda por palabras mezcla: el ska jamaicano es género
*Reggae* + estilo *Ska*, mientras que el ska punk es *Rock* + *Ska*.

Un género es una consulta a Discogs (género, estilo, país, años) más reglas
propias (estilos obligatorios o excluidos). Vienen definidos ska jamaicano,
rocksteady, early reggae, roots, dub, Two Tone, Oi!, street punk, punk 77 y ska
punk, y puedes crear los tuyos. Los discos se ordenan por cuántos
coleccionistas los tienen. Al pulsar uno, Domu busca sus enlaces y abre ese
disco, aunque MusicBrainz no lo tenga.

Los géneros con **«ocultar bandas RAC y nazis»** (Oi!, street punk) cruzan los
artistas con los etiquetados en MusicBrainz como RAC, nazi, NSBM, etc. (la
lista se descarga y se guarda una semana) y con tu propia lista de bloqueo. Como
se cruza por nombre, puede haber homónimos: la lista de ocultos tiene «Mostrar
igualmente».

Sin token, Discogs permite 25 consultas por minuto y no envía portadas; Domu
las busca entonces en Deezer, aceptando solo las que coinciden en artista y
título. Con un token gratuito (`DISCOGS_TOKEN`, en
discogs.com/settings/developers) llegan las portadas de Discogs y el límite sube a 60.

## Configuración (`backend/.env`)

| Variable        | Por defecto            | Uso |
|-----------------|------------------------|-----|
| `SEARXNG_URL`   | -                      | Instancia de SearXNG con `format=json`. Gratis y sin límites; recomendada |
| `BRAVE_API_KEY` | -                      | [Brave Search API](https://brave.com/search/api/). Sin ella se hace scraping de Brave, que limita tras pocas búsquedas |
| `DISCOGS_TOKEN` | -                      | Token personal de Discogs (gratis). Portadas de Discogs y más consultas por minuto en Géneros |
| `DOWNLOAD_DIR`  | `~/Música/Domu`        | Carpeta de descargas por defecto. Se cambia desde Ajustes y nunca puede estar dentro del programa |
| `HOST`          | `127.0.0.1`            | Interfaz de escucha |
| `ALLOWED_HOSTS` | -                      | Nombres extra aceptados en la cabecera `Host`, separados por comas |
| `PORT`          | `8787`                 | Puerto HTTP |
| `DATA_DIR`      | `data`                 | Blogs aprendidos, `settings.json` y el historial de descargas (`downloads.json`) |
| `STATIC_DIR`    | `../frontend/dist`     | Web compilada que sirve el backend |

## Seguridad

La API puede explorar carpetas, crearlas y escribir archivos, así que está
pensada para uso local:

- **Solo escucha en `127.0.0.1`** por defecto.
- **Sin CORS**: ninguna web de otro origen puede leer sus respuestas.
- **Protección contra DNS rebinding**: se rechaza cualquier petición cuya
  cabecera `Host` no sea `localhost`, `127.0.0.1`, `[::1]` o un nombre de
  `ALLOWED_HOSTS`. Si abres la app a tu red con `HOST=0.0.0.0`, añade ahí el
  nombre o la IP por los que accedes.
- **Rutas saneadas**: los nombres de archivo remotos no pueden salir de la
  carpeta de destino (`../`).

## Tests y CI

```bash
cd backend && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
cd frontend && npm run check && npm run build
```

Los tests de integración (`backend/src/itests.rs`) ejecutan el código real
contra un servidor HTTP simulado (wiremock): MediaFire válido, bloqueado e
inválido; MEGA borrado y una descarga completa que verifica, descifra y compara
el archivo final byte a byte; Pixeldrain; el filtrado de torrents; y la API
(cabecera `Host`, destinos prohibidos, explorador de carpetas).
GitHub Actions ejecuta todo lo anterior en cada push y pull request
(`.github/workflows/ci.yml`).

## API

| Método  | Ruta                        | Descripción |
|---------|-----------------------------|-------------|
| GET     | `/api/search?q=&deep=&album=` | Búsqueda en streaming (SSE: `status`, `warning`, `discography`, `progress`, `result`, `done`) |
| POST    | `/api/check`                | `{url}` → valida un enlace y devuelve metadatos y calidad |
| POST    | `/api/probe`                | `{url}` → calidad exacta (primer tema de un RAR) o lista de archivos de un torrent |
| GET     | `/api/downloads`            | Cola de descargas con su progreso |
| POST    | `/api/downloads`            | `{url, name?, dest?, cover?}` → encola una descarga si el enlace es válido |
| POST    | `/api/downloads/clear`      | Quita de la lista las descargas terminadas (los archivos se quedan) |
| DELETE  | `/api/downloads/{id}`       | Cancela una descarga activa o la quita de la lista |
| POST    | `/api/downloads/{id}/open`  | Abre su carpeta en el gestor de archivos |
| GET     | `/api/genres`               | Géneros (predefinidos y tuyos) y artistas bloqueados |
| POST    | `/api/genres`               | Crea o edita un género tuyo |
| DELETE  | `/api/genres/{id}`          | Borra un género tuyo |
| GET     | `/api/genres/{id}/explore`  | Discos del género (SSE: `status`, `result`, `error`) |
| POST    | `/api/genres/block`         | `{artist, blocked}` → oculta o muestra un artista en los géneros filtrados |
| GET     | `/api/art?artist=&album=`   | Portada de un disco (Deezer, con caché) |
| GET/PUT | `/api/settings`             | Carpeta de descargas por defecto |
| POST    | `/api/settings/open-dir`    | Abre la carpeta de descargas en el gestor de archivos |
| GET     | `/api/fs?path=`             | Subcarpetas de una ruta (selector de carpetas) |
| POST    | `/api/fs/mkdir`             | `{parent, name}` → crea una carpeta |
