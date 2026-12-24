# Autenticação e consultas do parceiro

Segundo o teste realizado em 24/12/2026 a partir deste servidor, o Zé aceitou o login em dois passos com código por e-mail e devolveu a sessão. Login direto sem MFA, senha errada, código errado e rotação por Set-Cookie continuam sem confirmação real.

As duas operações enviam POST para https://seller-api.ze.delivery/graphql com JSON contendo `operationName`, `query` e `variables`. O Content-Type é application/json. Origin e Referer têm o valor https://seu.ze.delivery. Para testes, `ZeClient::with_endpoint` aceita a URL completa do servidor local, incluindo o caminho.

| Operação | Variáveis | Resultado |
|---|---|---|
| sellerLogin | username e password | data.error.details.session_token indica que o Zé enviou o código por e-mail. Se data.login trouxer accessToken e refreshToken, devolve a sessão diretamente. |
| sellerConfirmLogin | username e sessionToken do desafio, code de seis dígitos ASCII | data.confirmLoginCode deve conter accessToken e refreshToken. |

O desafio pode passar entre processos. Use `LoginChallenge::into_parts()` para extrair o token temporário e o e-mail. Use `Email::into_inner()` para obter o texto e `Email::new()` para recuperá-lo. Reconstrua o desafio com `LoginChallenge::from_parts(token, email)`. A sessão também permite extração e reconstrução, na ordem acesso e renovação. Guarde esses valores em armazenamento protegido. A biblioteca mascara os tipos no Debug, mas as strings extraídas contêm os valores originais.

## Falhas

| Condição | Resultado |
|---|---|
| Entrada local inválida ou configuração HTTP inválida | InvalidInput ou Configuration |
| Falha de conexão, timeout ou interrupção do transporte | Network |
| HTTP 429 ou 5xx | Unavailable com o status |
| Login ou confirmação, HTTP 401 ou 403 com data.error reconhecível | LoginRejected ou CodeRejected conforme o passo |
| Login ou confirmação, HTTP 401 ou 403 com HTML ou corpo sem erro reconhecível | HttpStatus com o status original |
| data.error com código GQL_0001 | Api (erro de schema) |
| Login ou confirmação, errors[] preenchido em resposta 2xx, 401 ou 403 | Api, inclusive se também houver data |
| data.error no login sem token temporário válido | LoginRejected |
| data.error na confirmação | CodeRejected |
| Consulta com HTTP 401 | SessionExpired |
| Consulta com errors[] ou data.error em HTTP 2xx, 400 ou 403 | SessionExpired para autenticação reconhecida, Api para outro erro identificável |
| Consulta com HTTP 400 ou 403 sem erro identificável | HttpStatus |
| Redirecionamento, outro status, JSON inválido, dados ausentes ou tokens incompletos | UnexpectedResponse com a operação |

Os detalhes remotos de erro podem conter dados pessoais. Debug e Display dos erros omitem esses valores. SessionExpired fica reservado a operações que recebem uma sessão.

O cliente ignora proxies do ambiente para endpoints de loopback. O cliente usa timeout de 20 segundos, não armazena cookies, não segue redirecionamentos e não repete as operações automaticamente. Uma falha de rede pode ocorrer após o envio do código ou o consumo de uma tentativa. A validade de cinco minutos usada no n8n não foi confirmada pelo Zé. O SDK não impõe esse prazo nem renova sessões.

## Consultas com sessão

Cada consulta recebe a sessão e monta um Cookie sensível com os pares `seu_ze_access_token` e `seu_ze_refresh_token`. Esse transporte vem dos workflows e foi testado apenas com servidor local. Os tokens devem ser válidos como valores de cookie, sem espaços, controles ou separadores de cookie. HTTP 401 ou erro reconhecido de autenticação resulta em SessionExpired. HTTP 403 sem erro reconhecível mantém o status original. Não há nova tentativa nem login automático.

- `shop().status(&session)` consulta sellerStatus com variáveis vazias. Os indicadores opcionais is_open e is_time_inside_working distinguem loja aberta de horário de funcionamento. A ausência do objeto shop é resposta inesperada.
- `orders().active(&session)` consulta sellerActiveOrders com search e deliveryType nulos. A captura continha uma lista vazia. Campos do pedido preenchido foram inferidos da consulta e testados com exemplos fictícios. O resultado ActiveOrders separa os pedidos legíveis (orders) da contagem de elementos ilegíveis (unreadable). O número aceita texto não vazio ou inteiro. Campos opcionais inválidos ficam ausentes. Em payment, um elemento inválido preserva a posição com None. A ausência da lista ou um valor que não seja array resulta em UnexpectedResponse. Datas preservam o texto da API. Status e tipos desconhecidos preservam o valor em Unknown(String).
- O total vem em reais. Inteiros são convertidos por multiplicação verificada em i64. Para números de ponto flutuante, o SDK aceita o centavo mais próximo quando a diferença é de até 0,000001 centavo (ruído de float). Valores negativos, texto, frações maiores e valores fora da faixa ficam como None. Para floats, a faixa é inferior a 2^53 centavos, para preservar a distinção entre centavos consecutivos. Nome e endereço são acessíveis explicitamente e mascarados no Debug. CPF e e-mail do cliente ficam fora da consulta.

Nas consultas, o código tem prioridade sobre o tipo, e o tipo sobre o texto. Os códigos reconhecidos são UNAUTHENTICATED, UNAUTHORIZED, INVALID_TOKEN, TOKEN_EXPIRED e SESSION_EXPIRED, sem distinguir maiúsculas. Em HTTP 2xx ou 403, na ausência de código e tipo, o SDK procura no título ou nas mensagens os trechos “unauthenticated”, “unauthorized”, “token expired”, “invalid token”, “session expired” e “not authorized”. Em HTTP 400 só código ou tipo indicam expiração. HTTP 429 e 5xx continuam como Unavailable. O formato real da resposta de sessão vencida ainda precisa de confirmação.
