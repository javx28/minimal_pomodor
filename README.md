# Minimal Pomodoro

Temporizador de escritorio de 240 × 260 px para Linux con GTK4 y Cairo. GTK elige el backend de la sesión. En X11, la transparencia requiere un compositor activo.

## Compilar y abrir

Necesitas Rust, Cargo, un enlazador, `pkg-config` y los archivos de desarrollo de GTK **4.10 o superior** (`gtk4-devel` en Fedora).

```sh
cargo run --release
```

Para añadirlo al menú de aplicaciones, instala el ejecutable en un directorio que figure en el `PATH` de tu sesión gráfica y copia el lanzador al directorio de aplicaciones. Este ejemplo usa `~/.local/bin`.

```sh
cargo install --path . --root "$HOME/.local"
install -Dm644 io.github.minimal_pomodoro.MinimalPomodoro.desktop \
  "${XDG_DATA_HOME:-$HOME/.local/share}/applications/io.github.minimal_pomodoro.MinimalPomodoro.desktop"
```

## Uso

- Arrastra desde el reloj o una zona libre para mover la ventana. Pasa el cursor por encima para mostrar los controles.
- **Espacio** inicia o pausa. **R** reinicia. **S** cambia la fase. **F2** abre los ajustes. **Esc** cierra el popover o, desde la vista principal, la ventana.
- Por defecto, cada fase terminada abre la siguiente y espera a que la inicies. Activa **Iniciar siguiente fase** para encadenarlas.
- Cambiar la duración desde Ajustes modifica una fase sin empezar inmediatamente. Si ya la empezaste, el nuevo valor se aplica al reiniciar o al volver a esa fase.
- Las preferencias se guardan en `~/.config/minimal-pomodoro/config.toml`, o bajo `XDG_CONFIG_HOME` si está definido. Las notificaciones usan el servicio de escritorio. El sonido opcional usa `canberra-gtk-play`.

## Verificar

```sh
cargo test
desktop-file-validate io.github.minimal_pomodoro.MinimalPomodoro.desktop
```
