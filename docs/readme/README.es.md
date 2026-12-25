https://github.com/user-attachments/assets/c827f059-cfd7-4f6a-bed3-8b00411a7220

<p align="center">
  <strong>Una alternativa gratuita y de código abierto a Stardock Fences para Windows 11 y 10.</strong><br>
  Agrupa archivos en paneles de cristal, cambia de proyecto con pestañas y deja que tu agente de IA configure la distribución, la apariencia y las reglas de organización con la CLI integrada.
</p>

<p align="center">
  <a href="https://pecofence.jiang.jp/es/"><strong>Sitio web</strong></a>
  &nbsp;·&nbsp; <a href="#descarga-pecofence"><strong>Descarga PecoFence →</strong></a>
  &nbsp;·&nbsp; <a href="#tu-escritorio-configurado-por-tu-ia"><strong>IA + CLI</strong></a>
  &nbsp;·&nbsp; <a href="#míralo-en-acción">Míralo en acción</a>
  &nbsp;·&nbsp; <a href="../README.md">Documentación</a>
</p>

<p align="center">
  <a href="../../README.md">English</a>
  &nbsp;·&nbsp; <a href="README.zh-CN.md">简体中文</a>
  &nbsp;·&nbsp; <a href="README.zh-TW.md">繁體中文</a>
  &nbsp;·&nbsp; <a href="README.ja.md">日本語</a>
  &nbsp;·&nbsp; <a href="README.ko.md">한국어</a>
  &nbsp;·&nbsp; <a href="README.de.md">Deutsch</a>
  &nbsp;·&nbsp; <a href="README.fr.md">Français</a>
  &nbsp;·&nbsp; <strong>Español</strong>
  &nbsp;·&nbsp; <a href="README.pt-BR.md">Português (Brasil)</a>
  &nbsp;·&nbsp; <a href="README.ru.md">Русский</a>
  &nbsp;·&nbsp; <a href="README.it.md">Italiano</a>
</p>

---

<a id="pídele-a-tu-ia-que-lo-organice"></a>

## Tu escritorio, configurado por tu IA

**CLI incluida. Lista para tu agente de IA.**

Dile a tu agente de IA cómo quieres usar tu escritorio. Con `pecofence-cli`, incluida en la aplicación, Claude Code, Codex y Cursor pueden leer tu configuración actual y aplicar cambios directamente en PecoFence.

- **Configura con tus propias palabras.** Cambia temas, transparencia, tamaño de los iconos y ajustes globales, o modifica todos los grupos a la vez.
- **Organiza una vez y mantén el orden.** Crea grupos por proyecto, distribuye los iconos y agrega reglas que clasifiquen los archivos nuevos automáticamente.
- **Guarda tu configuración favorita.** Usa instantáneas para la distribución de los grupos y la exportación e importación de configuración para ajustes, reglas y distribuciones.

**Pruébalo con tu agente de IA**

Abre PecoFence y pega esta petición en tu agente de programación con IA:

> Configura mi escritorio con pecofence-cli. Primero lee la salida de pecofence-cli skill y pecofence-cli describe; luego revisa mis ajustes y grupos actuales. Haz una copia de mi configuración antes de cambiarla. Activa el modo oscuro y haz todos los grupos más transparentes.

La CLI está incluida. La edición de Microsoft Store agrega `pecofence-cli` al PATH. Con el ZIP portátil, indica a tu agente la ruta completa de `pecofence-cli.exe`.

<details>
<summary><strong>Conversación de ejemplo con un agente de programación</strong></summary>

> Pon los PDF de mi escritorio en un grupo Docs y clasifica allí también los PDF nuevos. Activa el modo oscuro y haz los grupos más transparentes.

```powershell
pecofence-cli config export "$env:USERPROFILE\pecofence-before-ai.json"
pecofence-cli snapshot save before-cleanup
pecofence-cli fence create --title Docs
pecofence-cli rule add --name PDFs --ext pdf --to Docs --index 0
pecofence-cli rule apply
pecofence-cli settings set theme dark
pecofence-cli fence set --all opacity clear
```

</details>

Para agentes y scripts: `describe` ofrece el catálogo de comandos y los esquemas JSON; `skill`, la guía del agente. Los resultados JSON indican qué cambió y los errores estructurados de la aplicación ayudan al agente a elegir el siguiente paso.

[Primeros pasos con la CLI →](../CLI.md#start-with-your-ai-agent)

## Dale un lugar a cada cosa

<p align="center">
  <img src="../assets/hero-es.png" alt="PecoFence: carpetas de proyecto, un PDF real y diseños originales en grupos nativos de Liquid Glass." width="1280">
</p>

## Míralo en acción

### Encuentra mientras escribes.

Pulsa **Ctrl + Alt + Espacio** y escribe. Los archivos y carpetas de tus grupos que coinciden
aparecen al instante, y **Entrar** abre uno. Los nombres chinos también se encuentran por pinyin.
Everything es una herramienta gratuita de búsqueda de archivos: activa la búsqueda con Everything en
Configuración, y también se busca en todo el equipo. La animación usa «Ctrl dos veces», que puedes
elegir como atajo en Configuración.

![Pulsar Ctrl dos veces abre la vista rápida con el cuadro de búsqueda; al escribir «meet» aparecen Meeting notes.docx de un grupo y dos archivos que Everything encontró en el equipo; la flecha elige uno y Entrar lo abre.](../assets/search.gif)

Para buscar solo en un grupo, haz clic en él y escribe: quedan a la vista solo los iconos que
coinciden. **Entrar** abre el seleccionado, **↓** pasa a los iconos y **Esc** vuelve a mostrarlos
todos.

### La carpeta correcta en los cuadros Abrir y Guardar.

En un cuadro Abrir o Guardar, cambia al Explorador de archivos y vuelve: el cuadro salta a la carpeta abierta allí.
**Ctrl+G** también salta allí, y un clic en un grupo de carpeta lleva a la carpeta de ese grupo. La función viene
desactivada de forma predeterminada, y PecoFence te la ofrece la primera vez que pueda ayudarte. Incluso desactivada,
**Entrar** en un resultado de la búsqueda de la vista rápida funciona con el cuadro: un cuadro Abrir abre el archivo,
y un cuadro Guardar va a su carpeta.

![Un cuadro Abrir en Documents salta a la carpeta Contracts tras pasar por el Explorador de archivos y volver, y a Designs tras un clic en ese grupo de carpeta.](../assets/dialog-jump.gif)

### Una ventana. Varios espacios de trabajo.

Mantén juntos los grupos relacionados como pestañas. Pasa de Project a Ideas con un clic y,
cuando necesites más espacio, arrastra una pestaña fuera para convertirla en su propio grupo.

![Dos grupos se unen en pestañas, se cambia entre Project e Ideas y luego una pestaña se separa en un grupo independiente.](../assets/tabs.gif)

### Tu escritorio, a un atajo de distancia.

Presiona **Ctrl + Alt + Espacio** y la vista rápida trae tus grupos por encima de la aplicación actual.
Toma lo que necesites y presiona **Esc** para volver.

![La vista rápida muestra los grupos del escritorio sobre una aplicación; un clic fuera o abrir un archivo devuelve a la aplicación.](../assets/peek.gif)

### Un grupo que se llena solo.

Un grupo inteligente muestra al momento el resultado de una búsqueda guardada. Elige una plantilla como
**Descargas de los últimos 7 días** y haz clic en **Crear**: los archivos nuevos que cumplen las condiciones
aparecen solos, y los archivos se quedan donde están.

![New smart fence… en el menú de un grupo abre una ventana pequeña; la plantilla Downloads of the last 7 days rellena las condiciones; Create pone en el escritorio un grupo con seis archivos, y una descarga nueva aparece sola en él.](../assets/smart.gif)

### Notas, tareas y más desde la tienda de plugins.

Instala lo que necesites en **Configuración → Herramientas**: notas, un reloj, el tiempo, tareas,
una cuenta atrás, el estado del PC, el historial del portapapeles y más. Un plugin solo puede hacer
lo que indica, y cada versión se comprueba automáticamente y se revisa. Tus notas y relojes de antes
se convierten solos en plugins, y tu propio script sigue pudiendo mostrar lo que imprime.

![Configuración → Herramientas muestra los plugins de la tienda y lo que hace cada uno; en el escritorio, el grupo del plugin Tareas tiene dos tareas, una de ellas marcada.](../assets/plugins.png)

Más en el manual: [grupos propios para cada escritorio virtual](https://pecofence.jiang.jp/es/manual/#vdesk) ([GIF](../assets/vdesk.gif)),
[iconos del escritorio que se quedan donde los pones](https://pecofence.jiang.jp/es/manual/#free-place) ([GIF](../assets/free-place.gif)) y
[Ctrl+Z para deshacer el último paso](https://pecofence.jiang.jp/es/manual/#undo) ([GIF](../assets/undo.gif)).

<sub>Animaciones del <a href="https://pecofence.jiang.jp/es/manual/">manual</a>. Los GIF se repiten automáticamente.</sub>

## Pequeños detalles que mejoran el día a día

| Experiencia | Qué obtienes |
| :--- | :--- |
| **IA + CLI** | `pecofence-cli`: **Configura con tus propias palabras.** Cambia temas, transparencia, tamaño de los iconos y ajustes globales, o modifica todos los grupos a la vez. |
| **Menos tiempo ordenando** | Reglas por tipo de archivo, extensión, nombre, comodines, destino del acceso directo, hora y tamaño. Los archivos nuevos encuentran su grupo solos. |
| **Grupos inteligentes** | Un grupo que muestra al momento el resultado de una búsqueda, como las descargas de los últimos 7 días o todos los archivos de más de 1 GB. Los archivos se quedan donde están. Ctrl+F filtra un grupo mientras escribes. |
| **Grupos para cada escritorio virtual** | Cada escritorio virtual de Windows puede tener sus propios grupos. Al cambiar de escritorio, aparecen poco a poco los grupos de ese escritorio. |
| **Cristal a la medida de tu escritorio** | Temas Fluent y Liquid Glass, modos claro y oscuro, colores por grupo, opacidad y tinte de iconos. |
| **Archivos como siempre** | Menús contextuales del Explorador de archivos, arrastrar y soltar, copiar y pegar, selección múltiple, miniaturas y vistas de iconos, lista y detalles. |
| **Ten tus carpetas a mano** | Coloca una carpeta en vivo sobre el escritorio. Navega por sus subcarpetas y ve los cambios al momento. El botón Atrás del ratón sube una carpeta y Adelante vuelve a entrar. |
| **Espacio cuando lo necesitas** | Contrae un grupo hasta su título. Pasa el cursor para expandirlo. Bloquea la distribución que te gusta. Haz doble clic en el escritorio para ocultar los grupos. Vuelve a hacer doble clic para recuperarlos. |
| **Herramientas de la tienda de plugins** | Notas, un reloj, el tiempo, tareas, una cuenta atrás, el estado del PC, el historial del portapapeles y más, que se instalan en Configuración → Herramientas. Un plugin solo puede hacer lo que indica, cada versión se comprueba automáticamente y se revisa, y una actualización que no pide nada nuevo se instala sola. Tu propio script sigue mostrando lo que imprime. [Escribe tu propio plugin](https://github.com/DayuanJiang/PecoFence-plugins) |
| **Siempre puedes volver atrás** | Instantáneas de distribución, copias de seguridad diarias, importación y exportación de la configuración e intercambio entre pantallas. |
| **Buscar un ajuste** | Escribe en el cuadro de arriba de la Configuración (Ctrl+F) para encontrar cualquier ajuste por sus palabras o por otros nombres comunes. |
| **Huella mínima** | Una aplicación nativa escrita en Rust que en reposo ocupa solo entre 2 y 5 MB de memoria (según el Administrador de tareas). El panel de Configuración en WebView2 se carga solo cuando hace falta. |

Las reglas de organización automática dejan los archivos en su ubicación original. Los movimientos
que inicias tú funcionan igual que en el Explorador de archivos.

[Explora la lista completa de funciones →](../FEATURES.md)

## Descarga PecoFence

<a href="https://apps.microsoft.com/detail/9MV6WG3XNWSX?mode=direct"><img src="https://get.microsoft.com/images/es%20dark.svg" alt="Consíguelo en Microsoft Store" width="200"></a>

La versión de Microsoft Store está firmada por Microsoft, se actualiza sola y nunca muestra el aviso de SmartScreen. La misma aplicación también está disponible como:

- **ZIP portátil**: descarga `pecofence-v<versión>-x64-portable.zip` desde la página de **Releases** de este repositorio, extrae el **ZIP completo** en una carpeta y ejecuta `pecofence.exe`.
- **Instalador**: `pecofence-v<versión>-x64-setup.exe`, en la misma página, instala PecoFence para tu usuario de Windows, con acceso en el menú Inicio y desinstalador.
- **winget**: `winget install DayuanJiang.PecoFence` instala la versión portátil y evita el aviso de SmartScreen.

<details>
<summary><strong>Requisitos, configuración y algunas notas útiles</strong></summary>

- Windows 10 1809 o posterior (versión de Microsoft Store: 2004 o posterior), o Windows 11 22H2 o posterior. La Configuración necesita Microsoft Edge WebView2 Runtime. Windows 11 lo incluye; en Windows 10 instálalo desde Microsoft si la Configuración no se abre.
- El primer inicio crea los grupos «Programas», «Carpetas», «Archivos y documentos» y «Escritorio» en el idioma que elijas. Los iconos del escritorio de Windows se restauran al salir.
- La configuración se guarda en `%APPDATA%\PecoFence\config.json`. Ejecuta la aplicación con `--portable` para guardarla en una carpeta `config` junto al ejecutable. Un archivo vacío llamado `.portable` junto a él hace lo mismo.
- El ZIP y el instalador no están firmados. Si Windows SmartScreen aparece en el primer inicio, elige **Más información → Ejecutar de todas formas**.

[Guía de la edición portátil](../PORTABLE.md) · [Guía de idiomas](../LOCALIZATION.md) · [Guía del instalador de Windows](../INSTALLER.md)

</details>

## Constrúyelo. Hazlo tuyo.

PecoFence tiene licencia Apache 2.0 y las contribuciones son bienvenidas: desde una traducción más
precisa hasta una interacción de escritorio mejor resuelta.

[Contribuir](../../CONTRIBUTING.md) · [Mejorar una traducción](../LOCALIZATION.md) · [Guía de desarrollo](../DEVELOPMENT.md)

## Code signing policy

Firma de código gratuita de [SignPath.io](https://about.signpath.io/), con certificado de la [SignPath Foundation](https://signpath.org/).

- Commits y revisiones: [Dayuan Jiang](https://github.com/DayuanJiang)
- Aprobación de firmas: [Dayuan Jiang](https://github.com/DayuanJiang)

Solo se firman los archivos que GitHub Actions compila a partir de una etiqueta de versión de este repositorio. Cada firma se aprueba a mano.

**Privacidad:** PecoFence busca actualizaciones en GitHub y envía [estadísticas de uso](../USAGE_STATS.md) al servicio de PecoFence. Las dos cosas se pueden desactivar en **Configuración › Acerca de**. La búsqueda de actualizaciones consulta la API de GitHub y, solo si GitHub no responde, el sitio web de PecoFence (pecofence.jiang.jp). En esa búsqueda no se envía nada más que la propia solicitud, que indica la versión de PecoFence. Lo que envías desde **Comentarios** llega al servicio de comentarios de PecoFence. La ventana de configuración funciona con Microsoft Edge WebView2, al que se aplica la [Declaración de privacidad de Microsoft](https://privacy.microsoft.com/privacystatement).

---

**Hecho para un escritorio al que da gusto volver.**  
[Licencia Apache 2.0](../../LICENSE) · [Avisos de terceros](../../third_party/README.md)
