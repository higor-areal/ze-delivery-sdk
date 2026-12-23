# Zé Delivery SDK

Biblioteca Rust independente para integrar com o Zé Delivery. Mantenha um único
crate enquanto ele atender ao projeto. O ponto de entrada é `src/lib.rs`.

## Trabalho no projeto

- Antes de editar código, testes, documentação ou configuração, apresente os
  arquivos, cenários, documentos, skills e riscos envolvidos. Aguarde o ok
  explícito para esse escopo. Leituras, buscas e testes podem fazer parte do
  diagnóstico anterior à aprovação.
- Use [karpathy-guidelines](.agents/skills/karpathy-guidelines/SKILL.md) antes de
  implementar e [code-simplifier](.agents/skills/code-simplifier/SKILL.md) para
  revisar o diff. Consulte
  [rust-best-practices](.agents/skills/rust-best-practices/SKILL.md) para decisões
  de ownership, erros e lints.
- Use nomes em inglês para arquivos, módulos, funções, tipos, variáveis, fixtures
  e testes. Escreva documentação, comentários e mensagens de asserts em
  português do Brasil. Preserve nomes e formatos definidos pelo contrato remoto.
- Mantenha a visibilidade dos módulos e tipos no mínimo necessário. Atualize o
  README e os exemplos ao mudar a interface pública da biblioteca.
- Use exemplos com dados fictícios. Mantenha credenciais, tokens, cookies e dados
  pessoais fora do Git, dos logs, dos erros públicos e das fixtures.
- Faça commits e pushes somente quando solicitados.

## Testes

- Use a skill [testes](.agents/skills/testes/SKILL.md) para escolher a menor
  camada que prova o comportamento. Prefira testes unitários para lógica local
  e testes de integração com servidor HTTP local para o contrato do cliente.
- Preserve os testes existentes. Se um teste estiver errado, falhar ou impedir a
  compilação, reporte o caso e peça aprovação antes de alterá-lo.
- Para corrigir um bug, acrescente um teste com descrição iniciada por
  `regressão:`. Demonstre que o teste falha pelo motivo esperado antes da
  correção e passa depois. Rode também a suíte afetada. Informe os comandos,
  a saída obtida e as verificações pendentes.
- Use [systematic-debugging](.agents/skills/systematic-debugging/SKILL.md) para
  falhas cuja causa ainda seja incerta. Consulte o README para os comandos do
  projeto.
