---
name: code-simplifier
description: Revise o diff do SDK após implementar uma mudança e simplifique o código preservando seu comportamento.
---

# Revisão de simplicidade

1. Leia o diff e os chamadores do trecho alterado. Confira se cada alteração
   entrega parte do comportamento solicitado.
2. Procure abstrações, desvios de fluxo, duplicação e estado que a mudança
   deixou sem uso. Mantenha explícitos os passos necessários para entender a
   operação.
3. Preserve a interface pública, os erros e os efeitos observáveis esperados.
   Em operações assíncronas, confira também a ordem dos efeitos quando ela
   fizer parte do contrato.
4. Execute as verificações indicadas pela skill [testes](../testes/SKILL.md)
   e informe o resultado observado.

Inspirado na [skill code-simplifier da Codebeat](https://github.com/codebeat/agent-skills-codex/blob/main/skills/code-simplifier/SKILL.md).
