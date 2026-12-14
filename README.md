# Build Hub

> 🇧🇷 **Português** · 🇺🇸 **[Read in English](README.en.md)**

**[⬇ Baixar a versão mais nova](../../releases)** · Windows 10/11 · português e inglês · **[English](README.en.md)**

Uma janela só para as builds de PC feitas sobre o larp: 28 builds conhecidas, separadas em **AMD** e **NVIDIA**, e qualquer outra que você adicionar pela pasta.

Todas as builds da lista publicam o código-fonte sob a GPL no GitHub, não distribuem programa sem o código e não mandam baixar de fora do GitHub (conferido em dezembro de 2026). Isso não garante que cada uma seja boa: só que não há sinal de golpe.

O Build Hub não traz nada do jogo, de nenhuma build nem da NVIDIA. Ele baixa cada build da página oficial no GitHub e confere o SHA-256 publicado. Os arquivos da NVIDIA ele não baixa: só confere a assinatura de um arquivo que você já tem.

## Aviso

- O Build Hub não é dono de nenhuma das builds da lista. Cada uma é do seu próprio autor; o hub só baixa da página oficial dela no GitHub.
- **Não temos nenhuma responsabilidade pelas builds**: nem pelo que fazem no seu PC, nem por travamentos, perda de save, arquivos estragados ou qualquer outro problema.
- **Nem todas as builds foram testadas.** Só as marcadas "testada" (VODKA, Whiskey, Sherex AMD e Clancy) foram usadas num PC de verdade, uma RX 9070 XT. As outras entraram na lista pela leitura do código e da página delas.
- Conferimos que cada build publica o código-fonte e não manda baixar de fora do GitHub, mas isso não garante que ela seja segura nem que funcione.
- O hub não traz nenhum arquivo do jogo nem da NVIDIA: você precisa da sua própria cópia do jogo.
- Faça backup dos seus saves antes de testar uma build nova.

O idioma (português ou inglês) se escolhe no topo da janela; na primeira vez, o hub segue o idioma do Windows.

**Use por sua conta e risco.** Esse aviso aparece na primeira vez que o hub abre e só some depois de "Entendi e aceito"; ele continua no topo da página Builds.

## Páginas

| Página | O que faz |
|---|---|
| **Builds** | No topo, o filtro **"Qual build para o seu PC?"**: escolha a placa, a memória de vídeo e a RAM (ou clique em **Usar a deste PC**) e o hub mostra a build recomendada e as outras indicadas, em ordem. Abaixo, a lista de builds para **AMD Radeon** ou **NVIDIA GeForce** (as que rodam nas duas aparecem nas duas), com o número de downloads de cada uma. As builds instaladas aparecem em cima e as que não estão no PC, embaixo. O hub procura builds já instaladas (Área de Trabalho, Downloads, Documentos, `C:\Games`) e adiciona uma build pela pasta. Mostra a versão mais nova de cada uma e baixa numa pasta nova e vazia (as atualizações ficam com o launcher de cada build). |
| **Renderização neural** | Instala, corrige e remove o AMDNR de cada build, encontra o NeuralHub e baixa o instalador oficial dele (só com o SHA-256 publicado). Confere o `nvngx_dlssnr.dll` que você escolher: precisa da assinatura digital válida da NVIDIA e da versão 310.8 ou mais nova. Tem links opcionais para o DLSS, o Ray Reconstruction e a geração de quadros no TechPowerUp. |
| **Saves** | Faz backup de cada save e copia o progresso de uma build para outra. Também tem o **Unificar saves**: o save mudado por último vai para as outras builds do mesmo formato, sempre com backup antes. O larp 1.3 e o AURA usam o formato `saves`; VODKA, forks e Clancy usam `storage`. |
| **Mapa** | O mapa de Leonida já pronto, com **mais de 8.700 locais** do [Open GTA 6 Map](https://github.com/fbritoferreira/gta6) (CC BY 4.0): colecionáveis, atividades, crime e lugares, em grupos com ícones e contagem. O mapa fica nítido em qualquer zoom (roda do mouse, arrastar, duplo clique); de longe os pinos viram bolhas com o número de itens. Clicando num pino aparece um cartão com descrição, foto e **"Já peguei"**; o progresso fica salvo no PC. Tem busca, filtros (esconder os já pegos, edição padrão sem os itens da Ultimate), **meus pontos** e listas para importar e exportar. Os dados são baixados do site do projeto na primeira vez e guardados em `BuildHub-dados\mapa\opengta6`. Em **Ligar ao jogo**, o teste que compara dois backups do save para o mapa um dia marcar sozinho. |
| **Desempenho** | **Qual build usar neste PC:** pela placa de vídeo e pelo que os logs mediram. Mostra a última vez que cada build rodou: placa vista pelo jogo, FPS médio, 10% piores e travadas. Avisa quando o jogo viu uma placa NVIDIA num PC AMD (o disfarce do AMDNR). |
| **PC** | Confere o arquivo de paginação, com o porquê e o passo a passo. Em **Programas abertos**, mostra os que pesam no jogo (navegadores, OBS, Discord, Spotify, Steam, Epic e outros launchers) e fecha cada um ou todos os marcados: primeiro pede para fechar, como clicar no X; se continuar aberto, aparece **Forçar**. Nada do Windows nem do driver da placa entra na lista. |

## Onde ficam as coisas

- `buildhub.ini`, ao lado do `BuildHub.exe`: as pastas das builds e o idioma.
- `BuildHub-dados\backups`: os backups de saves.
- `BuildHub-dados\downloads`: o instalador do NeuralHub.
- `BuildHub-dados\mapa`: o que você já pegou (`pegos.txt`), os filtros (`filtros.txt`), os seus pontos (`pontos.tsv`) e as listas exportadas.
- `BuildHub-dados\mapa\opengta6`: a cópia dos dados, do mosaico do mapa, dos pinos e das fotos do Open GTA 6 Map (pode apagar: o hub baixa de novo).

## Compilar

Precisa do Rust (a versão está em `rust-toolchain.toml`) no Windows:

```
cargo build --release
```

O programa sai em `target\release\BuildHub.exe`. Para publicar uma versão de teste: página **Actions** → **release** → **Run workflow**, com o nome da versão (por exemplo `teste5`).

## Licença

GPL-3.0-or-later (veja `LICENSE`). A origem do código está em `NOTICE`.
