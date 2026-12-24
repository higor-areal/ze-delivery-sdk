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

Cada consulta recebe a sessão e monta um Cookie sensível com os pares `seu_ze_access_token` e `seu_ze_refresh_token`. O teste real da main em 24/12/2026 confirmou o envio da sessão por Cookie e a leitura de sellerStatus e sellerActiveOrders. Os tokens devem ser válidos como valores de cookie, sem espaços, controles ou separadores de cookie. HTTP 401 ou erro reconhecido de autenticação resulta em SessionExpired. HTTP 403 sem erro reconhecível mantém o status original. Não há nova tentativa nem login automático.

- `shop().status(&session)` consulta sellerStatus com variáveis vazias. Os indicadores opcionais is_open e is_time_inside_working distinguem loja aberta de horário de funcionamento. A ausência do objeto shop é resposta inesperada.
- `orders().active(&session)` consulta sellerActiveOrders com search e deliveryType nulos. O teste real trouxe dois pedidos no formato esperado, com status DM_PICKED_UP e DM_EN_ROUTE, entrega RECEIVE, pagamentos CREDIT_CARD e PIX e total em ponto flutuante. As respostas incluíram Set-Cookie do Incapsula (proteção contra robôs), sem novos tokens nessa chamada. A renovação da sessão e a correspondência dos valores com o painel continuam sem confirmação. O resultado ActiveOrders separa os pedidos legíveis (orders) da contagem de elementos ilegíveis (unreadable). O número aceita texto não vazio ou inteiro. Campos opcionais inválidos ficam ausentes. Em payment, um elemento inválido preserva a posição com None. A ausência da lista ou um valor que não seja array resulta em UnexpectedResponse. Datas preservam o texto da API. Status e tipos desconhecidos preservam o valor em Unknown(String).
- O total vem em reais. Inteiros são convertidos por multiplicação verificada em i64. Para números de ponto flutuante, o SDK aceita o centavo mais próximo quando a diferença é de até 0,000001 centavo (ruído de float). Valores negativos, texto, frações maiores e valores fora da faixa ficam como None. Para floats, a faixa é inferior a 2^53 centavos, para preservar a distinção entre centavos consecutivos. Nome e endereço são acessíveis explicitamente e mascarados no Debug. CPF e e-mail do cliente ficam fora da consulta.

Nas consultas, o código tem prioridade sobre o tipo, e o tipo sobre o texto. Os códigos reconhecidos são UNAUTHENTICATED, UNAUTHORIZED, INVALID_TOKEN, TOKEN_EXPIRED e SESSION_EXPIRED, sem distinguir maiúsculas. Em HTTP 2xx ou 403, na ausência de código e tipo, o SDK procura no título ou nas mensagens os trechos “unauthenticated”, “unauthorized”, “token expired”, “invalid token”, “session expired” e “not authorized”. Em HTTP 400 só código ou tipo indicam expiração. HTTP 429 e 5xx continuam como Unavailable. O formato real da resposta de sessão vencida ainda precisa de confirmação.

## Detalhe do pedido

`orders().detail(&session, &order.number)` envia a consulta sellerOrderDetail com a variável number em texto. O resultado inclui identificação, data, status, nome do cliente, entrega, pagamento, itens, cobrança e histórico de status. Os preços e valores da cobrança seguem a mesma conversão em centavos de active(). Após a entrega, o endereço pode vir nulo. Um detalhe com número diferente do pedido solicitado é UnexpectedResponse. O detalhe foi testado na API real em 24/12/2026 com três pedidos ativos, todos sem itens ou eventos ilegíveis. Em cada um, o total da lista igualou o do detalhe, a soma dos itens igualou o subtotal e subtotal menos desconto mais frete igualou o total. Pelo SDK, pedido inexistente e pedido já entregue não foram testados.

Itens e histórico preservam a ordem da API. Uma lista ausente, nula ou de tipo inesperado resulta em None. Uma lista vazia resulta em Some com zero entradas. Cada objeto com pelo menos um campo legível entra em entries; cada elemento sem nenhum campo legível incrementa unreadable na respectiva lista. Campos opcionais ilegíveis ficam como None. Status desconhecidos preservam o texto original.

Detalhe ausente, nulo ou com número inutilizável resulta em UnexpectedResponse. A resposta real para um número inexistente ainda é desconhecida. A consulta do SDK foi validada com servidor local e o formato do HAR. A seleção de campos exclui CPF e e-mails.

## Histórico de pedidos

A consulta segue a captura HAR e foi verificada com servidor local. No teste real de 24/12/2026, o período de um dia operacional exigiu duas páginas, sem pedidos repetidos ou ilegíveis: a primeira com 50, a segunda com o restante e a terceira vazia. Vieram RECEIVE, TURBO e PICKUP; status DELIVERED, USER_CANCELLED, POC_ABANDONED e DM_CANCELLATION_REQUEST; e nota nula ou 5. Data, total, nome e pagamento vieram em todos, com as datas dentro do período. A correspondência dos valores com o painel não foi confirmada.

`orders().history(&session, &period, page)` envia a consulta sellerOrderHistory, somente leitura, com três variáveis:

```json
{
  "pagination": { "page": 1, "perPage": 50 },
  "period": { "start": "2026-12-23T09:00:00.000Z", "end": "2026-12-24T08:59:59.000Z" },
  "filter": { "orderStatus": [], "ratings": [], "courierEmail": "", "paymentMethods": [], "deliveryTypes": [] }
}
```

- **Período:** texto ISO 8601 em UTC, enviado sem validação local. Um período recusado pelo Zé segue a tabela de falhas (normalmente Api). O formato real da recusa é desconhecido.
- **Páginas:** começam em 1, com 50 pedidos fixos. A página 0 resulta em InvalidInput, sem chamada. O chamador avança até vir uma página sem pedidos legíveis e sem ilegíveis. O SDK não pagina sozinho, e muitas chamadas seguidas podem acionar a proteção contra robôs.
- **Filtros:** nenhum nesta versão. Na captura do portal, todas as listas de filtro foram vazias e a resposta trouxe entregas (RECEIVE) e retiradas (PICKUP).
- **Campos:** number, date, status, delivery_type, payment, discount, total, rating e customer. Desconto e total seguem a mesma conversão em centavos de active().
- **Avaliação:** na captura, a maioria dos pedidos tem `rating` nulo e os avaliados trazem rating.value inteiro (todos com 5). A escala **não está confirmada**; o SDK aceita número e deixa ausente qualquer outro formato.
- **Fora da consulta:** CPF, e-mails (inclusive courierEmail), cupom, código de entrega e endereço. O filtro courierEmail é enviado vazio. O Debug de HistoryOrder é mascarado, inclusive número e nome.

O resultado OrderHistory separa orders de unreadable, como em active(). Pedido sem número utilizável entra na contagem, campo opcional inválido fica como None e status ou tipos desconhecidos preservam o texto em Unknown(String). orderHistory ausente, nulo ou que não seja array resulta em UnexpectedResponse. Sessão vencida resulta em SessionExpired, sem nova tentativa.

## Produtos

`products().list(&session, filter, page)` consulta uma página do inventário com a operação de leitura `sellerProductInventory`. Cada chamada usa o Cookie e o tratamento de erros das demais consultas com sessão.

| Filtro | Variável `filters` |
|---|---|
| `ProductFilter::Available` | `{"availableDays":7}` |
| `ProductFilter::Unavailable` | `{"unavailableDays":7}` |
| `ProductFilter::All` | `{}` |

A consulta foi verificada com servidor local e o formato do HAR. No teste real de 24/12/2026, os três filtros responderam sem itens ilegíveis: ativados só trouxe itens ativos, desativados só inativos, sem produto em comum, e todos preservaram nome e preço; o código externo veio apenas em parte deles. Do catálogo inteiro foi lida só a primeira página, com 50 itens. A correspondência com o painel não foi confirmada. Os dois primeiros filtros vêm dos workflows, e o alcance da janela de sete dias ainda precisa de confirmação. Na captura, o portal enviou `{}` e `perPage: 30`. O SDK envia `perPage: 50` e começa na página 1. A página 0 resulta em `InvalidInput` antes do envio. O total de `paginationInfo` já divergiu dos itens recebidos. Avance até que `items` esteja vazio e `unreadable` seja zero.

Cada produto legível preserva o `productVariantId` em texto. Um ID ausente, de outro tipo, vazio ou composto apenas de espaços incrementa `unreadable`. Código externo, nome, disponibilidade e preço são opcionais. O preço ao consumidor usa a conversão dos pedidos para centavos, acessível por `Money::cents()`. Um preço inválido fica como `None`. Se `productInventory.items` estiver ausente ou tiver outro tipo que não seja uma lista, o resultado é `UnexpectedResponse`.

## Confirmação de retirada

A mutação `RegisterDeliveryWithCode` recebe `orderNumber` e `deliveryCode` em texto, com a sessão da loja no Cookie. O cliente informa o código no balcão. A lista e o detalhe de pedidos deixaram de expor o campo `Delivery.code`.

O SDK exige um booleano em `data.registerDeliveryWithCode.ok`. O valor verdadeiro produz `Confirmed`, o falso produz `Refused`, e qualquer outro formato produz `UnexpectedResponse`. Ambos os resultados incluem os inteiros não negativos `attempt` e `attempt_limit` quando legíveis e as mensagens com categoria e chave. O significado dos contadores é desconhecido. O painel registrou uma recusa com a chave `invalid_order_status_for_pickup_validation` para uma retirada já confirmada. O sucesso e a recusa por código incorreto ainda não foram observados no painel.

A confirmação altera o pedido, e o SDK não repete a chamada. Só `Confirmed` e `Refused` são respostas conclusivas do Zé. `InvalidInput` ocorre antes do envio. Com qualquer outro erro (rede, timeout, HTTP, `Api`, `SessionExpired` ou resposta inesperada), o resultado é desconhecido: consulte o pedido antes de tentar de novo, refazendo o login primeiro se a sessão expirou. No teste real pelo SDK em 24/12/2026, em uma retirada já entregue, a resposta foi `Refused` com os dois contadores em zero e a mesma chave, e o status continuou `Delivered`. A confirmação bem-sucedida pelo SDK ainda não foi testada no Zé real.

## Aceite de pedido

`orders().accept(&session, &number)` altera a loja pela mutação `sellerAcceptOrders`. O SDK envia o Cookie da sessão e a variável `orderNumbers` com um único número em texto, preservando zeros à esquerda.

O resultado exige uma lista `data.acceptOrders` com exatamente uma entrada para o pedido enviado. Um número em texto deve coincidir exatamente. Um inteiro sem sinal é comparado pelo valor numérico, como na consulta de detalhe. Uma resposta ausente, ambígua ou sem `success` booleano gera `UnexpectedResponse`. Erros GraphQL têm precedência sobre os dados.

`success: true` resulta em `Ok(Accepted)`. No teste real pelo SDK em 24/12/2026, um pedido de entrega em `Pending` retornou `Accepted` e o detalhe passou a `PocAccepted`. O aceite de retirada e de pedido `Transfered` pelo SDK não foi testado. Na captura, outro computador já havia aceitado o pedido e o painel recebeu `success: false`, que o SDK devolve como `Ok(NotAccepted)`. Consulte o status atual nessa situação. Qualquer erro diferente de `InvalidInput` deixa o resultado desconhecido. Consulte o pedido antes de repetir, refazendo o login primeiro se a sessão expirou. O SDK envia a mutação uma vez por chamada.
