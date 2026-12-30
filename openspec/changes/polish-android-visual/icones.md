# Ícones por contexto: regras

Cópia da tabela do app gpui, commit `8f3bc7a` da branch `feat/gpui-desktop` (`desktop-next/crates/ui/src/icons.rs`), já no GitHub. Os SVGs estão no mesmo commit, em `desktop-next/crates/ui/icons/`. Para lê-los sem trocar de branch: `git show 8f3bc7a:desktop-next/crates/ui/icons/landmark.svg`. Se a tabela mudar lá depois, vale esta até as branches se juntarem.

## Como o texto é lido

1. Minúsculas, sem acentos (também quando o acento vem separado da letra).
2. Dividido em palavras em tudo que não é letra sem acento, número ou hífen. Vale para o título e para a primeira URL do login, inteira, como foi salva. URL inválida não dá erro: é só texto.
3. Decide a primeira palavra do texto que esteja em alguma regra. Só palavras inteiras.
4. O título vem antes do site. Sem palavra conhecida nos dois, vale o tipo.
5. Cartão, identidade e Wi-Fi usam sempre o tipo. Passkey usa as regras e o ícone de login; documento, os de nota. Notas, chaves SSH e passkeys não têm site.

## Regras

| Contexto | Ícone | Matiz | Palavras |
|---|---|---|---|
| Cripto | `bitcoin` | amarelo | bitcoin cripto crypto binance coinbase ethereum mercadobitcoin |
| Banco e finanças | `landmark` | verde | banco bank nubank itau bradesco santander caixa inter paypal picpay wise invest corretora |
| Governo e documentos | `scale` | azul | gov receita detran cartorio inss tribunal justica |
| Desenvolvimento | `code` | roxo | github gitlab bitbucket docker npm crates stackoverflow jira vercel dev |
| Servidores | `server` | ciano | servidor server homelab vps ssh nas proxmox hetzner digitalocean |
| Bancos de dados | `database` | ciano | postgres mysql mongodb redis database supabase |
| Rede e roteador | `router` | ciano | roteador router modem mikrotik unifi firewall |
| Inteligência artificial | `sparkles` | roxo | claude anthropic openai chatgpt gemini huggingface |
| Trabalho | `briefcase` | azul | linkedin trabalho vaga gupy indeed slack notion trello escritorio |
| E-mail | `mail` | vermelho | gmail email e-mail outlook proton mail correio |
| Conversas e redes | `message-circle` | azul | whatsapp telegram discord instagram facebook twitter reddit mastodon tiktok |
| Vídeo e streaming | `play` | vermelho | streaming netflix youtube disney hbo globoplay prime twitch tv |
| Música | `music` | verde | spotify deezer musica music soundcloud |
| Jogos | `gamepad-2` | roxo | jogo jogos game games steam playstation xbox nintendo epic |
| Fotografia | `camera` | ciano | foto fotos fotografia photo camera flickr |
| Design | `palette` | vermelho | figma canva adobe design dribbble |
| Nuvem e arquivos | `cloud` | azul | nuvem cloud drive dropbox icloud onedrive nextcloud aws azure |
| Comida | `utensils` | amarelo | ifood restaurante comida rappi pizza supermercado |
| Compras | `shopping-bag` | amarelo | loja shop amazon mercadolivre shopee magalu aliexpress ebay compras |
| Entregas | `package` | amarelo | correios entrega fedex dhl transportadora |
| Viagem | `plane` | ciano | viagem latam gol azul airbnb booking hotel decolar passagem |
| Carro e transporte | `car` | neutro | uber carro 99 estacionamento seguro pedagio |
| Saúde | `heart-pulse` | vermelho | saude hospital plano unimed farmacia clinica medico |
| Academia | `dumbbell` | amarelo | academia gym treino smartfit strava |
| Pets | `paw-print` | amarelo | pet veterinario cachorro gato petz |
| Estudos | `graduation-cap` | azul | escola faculdade universidade curso udemy coursera alura |
| Leitura e notícias | `newspaper` | neutro | jornal noticia noticias folha estadao medium kindle livro |
| Eventos | `ticket` | roxo | ingresso ingressos cinema show evento sympla |
| Contas da casa | `zap` | amarelo | energia luz agua gas enel sabesp condominio |
| Telefonia | `smartphone` | roxo | vivo claro tim operadora celular telefone |
| Alarme e segurança | `bell-ring` | vermelho | alarme alarm portao camera-ip cofre |

## Tipos

| Tipo | Ícone | Matiz |
|---|---|---|
| Login, passkey | `key-round` | neutro |
| Cartão | `credit-card` | verde |
| Nota, documento | `file-text` | neutro |
| Identidade | `id-card` | azul |
| Wi-Fi | `wifi` | ciano |
| Chave SSH | `terminal` | neutro |

Na folha "Novo item", 2FA usa `shield-check` e senha usa `dices`, os dois no matiz neutro.

## Matizes (RRGGBBAA)

| Matiz | Desenho claro | Fundo claro | Desenho escuro | Fundo escuro |
|---|---|---|---|---|
| azul | `1d4ed8ff` | `dbeafeff` | `93c5fdff` | `1e3a8a66` |
| verde | `15803dff` | `dcfce7ff` | `86efacff` | `14532d66` |
| roxo | `7e22ceff` | `f3e8ffff` | `d8b4feff` | `581c8766` |
| amarelo | `a16207ff` | `fef9c3ff` | `fde047ff` | `713f1266` |
| ciano | `0e7490ff` | `cffafeff` | `67e8f9ff` | `164e6366` |
| vermelho | `be123cff` | `ffe4e6ff` | `fda4afff` | `88133766` |
| neutro | `onSecondaryContainer` | `secondaryContainer` | `onSecondaryContainer` | `secondaryContainer` |

O neutro usa as cores do aparelho (D7).

## Casos de teste

| Tipo | Título | Site | Ícone |
|---|---|---|---|
| nota | Alarme do escritório | | `bell-ring` |
| login | Conta da Ana | github.com | `code` |
| login | ITAÚ | | `landmark` |
| login | ITAÚ, com o acento separado (U+0301) | | `landmark` |
| login | Conta da Ana | exemplo.com | `key-round` |
| login | Clube de golfe | | `key-round` |
| login | GitHub | netflix.com | `code` |
| login | E-mail pessoal | | `mail` |
| login | Banco Exemplo | | `landmark` |
| login | Conta | https://github.com/login?x=1 | `code` |
| login | Conta | isto não é uma url | `key-round` |
| login | (vazio) | | `key-round` |
| chave SSH | Homelab | | `server` |
| passkey | Loja Online | | `shopping-bag` |
| cartão | Banco Nubank | | `credit-card` |
| identidade | Trabalho | | `id-card` |
| Wi-Fi | Academia | | `wifi` |
