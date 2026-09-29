<section class="help">
  <h1>Cómo funciona</h1>
  <p class="lead">DownloadMusic busca discos en blogs, en la web y en torrents, y solo te enseña los enlaces que puede descargar ahora mismo.</p>

  <div class="grid">
    <article>
      <h2>Enlaces verificados</h2>
      <p>Cada enlace de MEGA, MediaFire o Pixeldrain se comprueba contra el propio servidor. Los caídos o retirados no aparecen.</p>
    </article>
    <article>
      <h2>Torrents con semillas reales</h2>
      <p>Se conecta con los pares de cada torrent y solo lo muestra si alguno confirma que lo tiene completo.</p>
    </article>
    <article>
      <h2>Calidad comprobada</h2>
      <p>Lee el inicio de cada archivo para saber si es FLAC o MP3 y su bitrate. «Ver kbps» analiza el primer tema de un RAR.</p>
    </article>
    <article>
      <h2>Búsqueda profunda</h2>
      <p>Trae la discografía de MusicBrainz, busca disco por disco y rastrea torrents. Tarda en torno a un minuto.</p>
    </article>
  </div>
</section>

<style>
  .help { max-width: 820px; padding-top: 8px; }
  h1 { margin: 0; font-size: 26px; font-weight: 650; letter-spacing: -0.02em; }
  .lead { margin: 8px 0 28px; font-size: 15px; color: var(--text-2); max-width: 60ch; line-height: 1.6; }
  .grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 12px; }
  article { padding: 18px; border-radius: var(--r-md); background: var(--surface); border: 1px solid var(--border); }
  article:first-child { background: linear-gradient(160deg, var(--accent-soft), transparent 70%), var(--surface); }
  h2 { margin: 0 0 6px; font-size: 14.5px; font-weight: 600; }
  article p { margin: 0; font-size: 13.5px; color: var(--text-2); line-height: 1.55; }
  @media (max-width: 640px) { .grid { grid-template-columns: 1fr; } }
</style>
