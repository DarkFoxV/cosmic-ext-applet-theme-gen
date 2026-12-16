# cosmic-ext-applet-theme-gen

Applet do COSMIC que gera um tema automaticamente a partir do wallpaper atual.

## Como funciona

1. Lê o wallpaper atual do cosmic-config (`com.system76.CosmicBackground`).
2. Extrai uma paleta de 5 cores da imagem (k-means em RGB, imagem reduzida para 64×64).
3. Escolhe o cluster mais cromático como `accent` (com chroma/lightness ajustados para ficar legível em dark e light) e tinge as superfícies e controles com o matiz dele: `bg_color` (janela), `primary_container_bg`/`secondary_container_bg` (containers, barras laterais, diálogos) e `neutral_tint` (controles). Wallpapers sem cor ficam neutros.
4. Escreve `ThemeBuilder` + `Theme` em `com.system76.CosmicTheme.{Dark,Light}` via cosmic-config, igual o cosmic-settings faz.
5. Exporta o tema para GTK3/GTK4 (`~/.config/gtk-{3,4}.0/gtk.css` + `cosmic/{dark,light}.css`) e Qt via qt5ct/qt6ct (`~/.config/qt{5,6}ct/colors/Cosmic*.conf` e seleção no `qt*ct.conf`), usando os exports do próprio cosmic-theme.
6. A cada 2 s verifica se o wallpaper mudou; se mudou e a opção automática estiver ligada, regenera.

O popup do applet tem o toggle "Automatic from wallpaper", os swatches da paleta, sliders de **Contrast** (separação entre fundo/containers; mais alto deixa o dark mais preto e os containers mais destacados) e **Vibrancy** (saturação do accent e da tinta das superfícies), aplicados ~300 ms depois que você para de mexer, e uma grade de wallpapers em cards com thumbnails do diretório do wallpaper atual (clicar troca o wallpaper e regenera o tema). A config fica em `~/.config/cosmic/com.darkfox.CosmicThemeGen/v2/` (defaults `contrast = 0.5`, `vibrancy = 0.5`).

## Build e instalação (distrobox debian)

Tudo é feito dentro do container `debian`:

```sh
distrobox enter debian -- bash -lc 'cd /home/darkfox/Documentos/Projetos/cosmic-ext-applet-theme-gen && just deps'
# Rust via rustup é instalado uma vez em /opt/cargo + /opt/rustup (fora do container não mexe no host)
distrobox enter debian -- bash -lc 'cd /home/darkfox/Documentos/Projetos/cosmic-ext-applet-theme-gen && just install'
```

`just install` instala em `~/.local` por padrão (binário em `~/.local/bin`, `.desktop` em `~/.local/share/applications` e ícone em `~/.local/share/icons`), que é compartilhado com o host para o COSMIC achar o applet. Use `PREFIX=... just install` para mudar.

Outros recipes: `just run`, `just test`, `just check`, `just uninstall`.

Depois de instalar, adicione o applet "Wallpaper Theme Generator" no painel do COSMIC.

## Estrutura

- `src/theme.rs` — leitura do wallpaper, extração da paleta e aplicação do tema.
- `src/app.rs` — applet libcosmic (painel, popup, subscriptions).
- `src/config.rs` — config do applet (`enabled`, último wallpaper aplicado).

## Limitações conhecidas

- `shortcut:` só ajusta `accent`, `bg_color` e `neutral_tint` do builder; não gera theme bundle nem templates para terminais; atualizar se precisar desses apps.
- `shortcut:` wallpapers por diretório usam o primeiro arquivo em ordem alfabética; rotação dentro da pasta não dispara regeneração até o path mudar; atualizar se rotação precisar gerar tema.
- `shortcut:` aplica direto nos configs live `Dark`/`Light` sem `sync_active` do theme bundle store; o cosmic-settings pode ressincronizar o bundle ativo ao salvar outra opção de tema; atualizar se isso incomodar.
- Não gera tema para `Source::Color` (wallpaper sólido/gradiente), só para imagem.
