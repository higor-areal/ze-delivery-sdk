# Autenticação do parceiro

Os formatos de login e confirmação foram deduzidos dos workflows n8n. Os HAR disponíveis começavam com uma sessão já aberta. A compatibilidade com respostas reais, o login direto e uma eventual rotação de tokens por Set-Cookie ainda precisam de confirmação.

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
| HTTP 401 ou 403 com data.error reconhecível | LoginRejected ou CodeRejected conforme o passo |
| HTTP 401 ou 403 com HTML ou corpo sem erro reconhecível | HttpStatus com o status original |
| data.error com código GQL_0001 | Api (erro de schema) |
| errors[] preenchido em resposta 2xx, 401 ou 403 | Api, inclusive se também houver data |
| data.error no login sem token temporário válido | LoginRejected |
| data.error na confirmação | CodeRejected |
| Redirecionamento, outro status, JSON inválido, dados ausentes ou tokens incompletos | UnexpectedResponse com a operação |

Os detalhes remotos de erro podem conter dados pessoais. Debug e Display dos erros omitem esses valores. SessionExpired fica reservado a operações que recebem uma sessão.

O cliente ignora proxies do ambiente para endpoints de loopback. O cliente usa timeout de 20 segundos, não armazena cookies, não segue redirecionamentos e não repete as operações automaticamente. Uma falha de rede pode ocorrer após o envio do código ou o consumo de uma tentativa. A validade de cinco minutos usada no n8n não foi confirmada pelo Zé. O SDK não impõe esse prazo nem renova sessões.
