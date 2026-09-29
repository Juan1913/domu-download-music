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
   de cada blog de Blogger conocido. Los blogs que aportan enlaces se recuerdan
   en `backend/data/blogs.txt` (la lista inicial es `blogs.seed.txt`). Con la
   **búsqueda profunda** se trae además la discografía de MusicBrainz y se busca
   disco por disco, en la web y en torrents.
2. **Extracción.** Enlaces de MEGA (formatos nuevo y antiguo, archivos y
   carpetas), MediaFire, Pixeldrain y magnets. El título del disco sale del texto
   que rodea al enlace. En posts que no tratan del grupo (recopilatorios,
   versiones) solo cuentan los enlaces cuya etiqueta nombra al grupo.
3. **Verificación.** Nada se muestra sin comprobarlo:
   - **MEGA**: la API tiene que emitir una URL de descarga y la clave tiene que
     descifrar el nombre del archivo.
   - **MediaFire**: la API **y** la página de descarga. Los archivos retirados
     por copyright siguen como `ready` en la API, pero la página redirige a
     `error.php`.
   - **Pixeldrain**: su API de información.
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

## Configuración (`backend/.env`)

| Variable        | Por defecto            | Uso |
|-----------------|------------------------|-----|
| `SEARXNG_URL`   | -                      | Instancia de SearXNG con `format=json`. Gratis y sin límites; recomendada |
| `BRAVE_API_KEY` | -                      | [Brave Search API](https://brave.com/search/api/). Sin ella se hace scraping de Brave, que limita tras pocas búsquedas |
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
| GET     | `/api/search?q=&deep=`      | Búsqueda en streaming (SSE: `status`, `warning`, `discography`, `progress`, `result`, `done`) |
| POST    | `/api/check`                | `{url}` → valida un enlace y devuelve metadatos y calidad |
| POST    | `/api/probe`                | `{url}` → calidad exacta (primer tema de un RAR) o lista de archivos de un torrent |
| GET     | `/api/downloads`            | Cola de descargas con su progreso |
| POST    | `/api/downloads`            | `{url, name?, dest?, cover?}` → encola una descarga si el enlace es válido |
| POST    | `/api/downloads/clear`      | Quita de la lista las descargas terminadas (los archivos se quedan) |
| DELETE  | `/api/downloads/{id}`       | Cancela una descarga activa o la quita de la lista |
| POST    | `/api/downloads/{id}/open`  | Abre su carpeta en el gestor de archivos |
| GET/PUT | `/api/settings`             | Carpeta de descargas por defecto |
| POST    | `/api/settings/open-dir`    | Abre la carpeta de descargas en el gestor de archivos |
| GET     | `/api/fs?path=`             | Subcarpetas de una ruta (selector de carpetas) |
| POST    | `/api/fs/mkdir`             | `{parent, name}` → crea una carpeta |
