---
name: testes
description: Escreva, revise e execute testes unitários, de integração e de regressão do SDK.
---

# Testes do SDK

1. Escreva em uma frase o comportamento observável que cada teste prova.
   Coloque testes de lógica local junto ao código, em `#[cfg(test)] mod tests`.
   Coloque testes da API pública em `tests/`. Para o cliente HTTP, use um
   servidor local, dados fictícios e respostas controladas.
2. Reaproveite fixtures com estado independente por cenário. Mantenha a ação
   visível no teste e verifique retornos, erros e efeitos que façam parte do
   contrato. Use nomes de funções em inglês e mensagens de asserts em
   português do Brasil.
3. Preserve os testes existentes. Peça aprovação antes de corrigir um teste
   existente que esteja errado ou impeça a compilação.
4. Para uma correção, acrescente uma descrição iniciada por `regressão:` no
   teste. Execute `cargo test --locked <nome_do_teste>` e confirme a falha
   esperada antes da correção. Após corrigir, repita o comando e rode
   `cargo test --locked`. Confirme que o filtro executou o teste esperado.
5. Informe os comandos, o resultado observado e qualquer verificação pendente.
