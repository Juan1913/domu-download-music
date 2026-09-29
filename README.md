# DownloadMusic

Buscador de discos con **enlaces verificados**. Rastrea blogs y la web en busca de
enlaces de **MEGA**, **MediaFire** y **Pixeldrain**, comprueba cada uno contra el
propio servidor y muestra solo los que siguen disponibles, separados en dos
calidades: **Lossless (FLAC)** y **MP3**. Las descargas se hacen desde la app.

- `backend/`: Rust (axum + tokio + reqwest)
- `frontend/`: Svelte 5 + Vite + TypeScript

## Arranque

```bash
./dev.sh                 # backend en :8787 + frontend en http://localhost:5173
```

Producción (un solo proceso sirve la API y la web):

```bash
cd frontend && npm install && npm run build
cd ../backend && cargo run --release   # http://localhost:8787
```

## Cómo funciona

1. **Descubrimiento**: Brave Search (3 consultas por búsqueda) + el buscador interno
   de cada blog de Blogger conocido (`backend/data/blogs.txt`). Cada blog de
   Blogger que aporta enlaces se añade solo a esa lista, así que la cobertura
   crece con el uso.
2. **Extracción**: detecta enlaces de MEGA (formatos nuevo y antiguo, archivos y
   carpetas), MediaFire y Pixeldrain. Toma el título del disco del texto que hay
   sobre el enlace. Si el post no trata del grupo buscado (recopilatorios,
   versiones), solo se aceptan los enlaces cuya etiqueta nombra al grupo.
3. **Verificación**: cada enlace se valida contra el host.
   - MEGA: la API tiene que emitir una URL de descarga y la clave tiene que
     descifrar el nombre del archivo.
   - MediaFire: la API **y** la página de descarga. Un archivo retirado por
     copyright sigue apareciendo como `ready` en la API, pero la página
     redirige a `error.php`.
   - Pixeldrain: su API de información.

   Los enlaces caídos no se muestran.
4. **Calidad**: se descargan los primeros 128 KB del archivo (descifrados, en el
   caso de MEGA) y se inspeccionan. En un ZIP o RAR se leen los nombres de dentro
   (`.flac` o `.mp3`). Si el audio está almacenado sin comprimir, o es un archivo
   suelto, se lee la cabecera real: bitrate y CBR/VBR del MP3, o bits y frecuencia
   del FLAC (p. ej. 24-bit / 96 kHz). Si esto no es posible, se recurre al nombre,
   al texto del post y, por último, al tamaño. La interfaz indica de cuál de estas
   fuentes sale cada calidad.
   - En un ZIP comprimido, los kbps salen solos: el trozo inicial se puede descomprimir.
   - En un RAR comprimido hay que pulsar el botón **«Ver kbps»**. Descarga solo el
     primer tema (unos pocos MB), lo extrae y lee su cabecera. En los MP3 VBR
     muestra el bitrate medio (cabecera Xing/VBRI).

## Buscador web recomendado: SearXNG local (gratis e ilimitado)

Brave sin clave bloquea tras unas pocas búsquedas. La solución gratuita es un
SearXNG propio, que reparte cada consulta entre Google, Bing, DuckDuckGo, etc.

```bash
cd searxng && docker compose up -d      # queda en http://localhost:8888 (solo local)
```

El backend lo detecta a través de `backend/.env` (`SEARXNG_URL=http://localhost:8888`).
Si SearXNG responde, Brave no se usa. El contenedor se reinicia solo con Docker.
Si no tienes `searxng/settings.yml`, créalo con este contenido
(`secret_key` puede ser cualquier cadena aleatoria):

```yaml
use_default_settings: true
server: { secret_key: "cambia-esto", limiter: false, image_proxy: false }
search: { safe_search: 0, formats: [html, json] }
```

## Configuración (variables de entorno o `backend/.env`)

| Variable        | Por defecto          | Uso |
|-----------------|----------------------|-----|
| `HOST`          | `127.0.0.1`          | Interfaz de escucha. Solo local por defecto: la API explora carpetas y escribe archivos |
| `PORT`          | `8787`               | Puerto HTTP |
| `DOWNLOAD_DIR`  | `~/Música/DownloadMusic` | Carpeta de descargas por defecto. Se puede cambiar desde la app y nunca puede estar dentro de la carpeta del programa |
| `DATA_DIR`      | `data`               | Donde vive `blogs.txt` |
| `STATIC_DIR`    | `../frontend/dist`   | Web compilada que sirve el backend |
| `BRAVE_API_KEY` | —                    | [Brave Search API](https://brave.com/search/api/) (tiene capa gratuita). Recomendado |
| `SEARXNG_URL`   | —                    | Instancia SearXNG propia con `format=json` activado |

Sin `BRAVE_API_KEY`, se hace scraping del HTML de Brave. Si Brave limita las
peticiones (HTTP 429), ese motor se pausa 10 minutos y la búsqueda sigue solo con
los blogs conocidos. La interfaz lo avisa.

## API

| Método | Ruta                  | Descripción |
|--------|-----------------------|-------------|
| GET    | `/api/search?q=`      | Búsqueda en streaming (Server-Sent Events: `status`, `warning`, `progress`, `result`, `done`) |
| POST   | `/api/check`          | `{url}` → valida un enlace y devuelve su metadata y calidad |
| POST   | `/api/probe`          | `{url}` → kbps exactos: descarga solo el primer tema del RAR/ZIP (máx. 40 MB) |
| GET    | `/api/downloads`      | Cola de descargas con su progreso |
| POST   | `/api/downloads`      | `{url, name?, dest?}` → encola una descarga (solo si el enlace es válido); `dest` elige otra carpeta |
| DELETE | `/api/downloads/{id}` | Cancela una descarga activa o la quita de la lista |
| POST   | `/api/downloads/{id}/open` | Abre la carpeta de la descarga en el gestor de archivos |
| GET/PUT | `/api/settings`      | Carpeta de descargas por defecto (`{download_dir}`), guardada en `data/settings.json` |
| GET    | `/api/fs?path=`       | Subcarpetas de una ruta (selector de carpetas) |
| POST   | `/api/fs/mkdir`       | `{parent, name}` → crea una carpeta |

## Tests

```bash
cd backend && cargo test
cd frontend && npm run check
```
