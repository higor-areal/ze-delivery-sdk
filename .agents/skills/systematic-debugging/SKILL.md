---
name: systematic-debugging
description: Investigue falhas de causa incerta no SDK, incluindo erros HTTP, parsing e testes intermitentes.
---

# Depuração

1. Registre o comportamento esperado, o observado e a menor reprodução possível.
2. Siga o comportamento pela montagem da requisição, transporte, interpretação da
   resposta e retorno ao chamador, conforme o cenário. Use identificadores,
   status e metadados pertinentes. Preserve a confidencialidade de cookies,
   tokens e dados pessoais.
3. Proponha uma hipótese a partir da primeira divergência demonstrada. Varie um
   fator por vez e confirme a causa com um teste focado.
4. Quando a tarefa incluir a correção, siga
   [AGENTS.md](../../../AGENTS.md) e [testes](../testes/SKILL.md) para registrar
   a regressão e verificar a falha antes, o sucesso depois e a suíte afetada.
