---
name: karpathy-guidelines
description: Escolha a solução mais direta para funcionalidades, correções e refatorações no SDK.
---

# Simplicidade na implementação

1. Defina o comportamento que o usuário da biblioteca pode observar e as
   situações que devem continuar funcionando.
2. Confira o contrato da operação e procure tipos, funções e fixtures que
   possam ser reaproveitados.
3. Adicione dependências, traits e configuração quando o comportamento pedido
   exigir essas escolhas. Mantenha cada edição ligada ao pedido.
4. Escolha uma verificação que prove o resultado com a skill
   [testes](../testes/SKILL.md).
5. Revise o diff com [code-simplifier](../code-simplifier/SKILL.md).

Inspirado nas [diretrizes da comunidade derivadas de observações de Andrej Karpathy](https://github.com/multica-ai/andrej-karpathy-skills).
