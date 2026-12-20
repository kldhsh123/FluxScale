param([Parameter(Mandatory)][string]$Root)
$ErrorActionPreference='Stop'
$expected = @{
    'rife-v4.26/weights.bin' = 'ab32e5855388c3cfde0259c58f8b37476fc7b267c27358247235e3b8d6c66b1d'
    'rife-v4.26/manifest.json' = '1a94634a53bcf4402d16894ccbccdf06a6ab6a24880e36904910779dd5601ac4'
    'rife-v4.22-lite/weights.bin' = '2c23315e5cfacb7a59bf6bec9ed1788733d6b8c518c97da0c4f226ad649e0ceb'
    'rife-v4.22-lite/manifest.json' = '2c36a5b739b35a7f7437bbc9bd167b14fef8924ee994c39624ce4843f9069944'
    'fsfg-pro/graph.json' = 'd79ac2b424e6a6c33c2076c3e06eaaf9528b461c9b3266da038584f4fcbc342f'
    'fsfg-pro/manifest.json' = 'f5412d6d37dffa81b7d0fea8c95b8902a756a8a40b5c74fa9d7e5ea25a59c17a'
    'fsfg-pro/motion.bin' = 'c74702bab39a9c66faa2a6a9d6960dec6257c0c3c7fd3b1a09f8725259f7ad16'
    'fsfg-lite/graph.json' = 'db52a0bc7efd62fb97735815dd8d0e8609c81ee342a9bf2583fc1c07738f8e5f'
    'fsfg-lite/manifest.json' = 'd2b113f20f54d0b96834737f0b2ab612aabba320bdd14cc2aaefa5ea70467161'
    'fsfg-lite/motion.bin' = '50b8f939136218649d5fd876fbb2d656529aadc1aea6a6eb31dd86a35cdaa488'
    'fsfg-base/motion.bin' = '8e31a2b9b16c6c2a0dc1a5c78bd37abe0f18e4529288dbc4fcf214e27c5ea78c'
    'fsfg-base/manifest.json' = '9d20259b14c328fc857668dd207c536b6bb74bf6c091e45583019a437ae4533e'
    'fsfg-base/graph.json' = 'af88832fba64386492a8559fc6b6d4d5486677d958deb87a4f4b7ff8d8fd9835'
    'frayxel/motion.json' = '4ce11857b4ad32590dd545b908399bb71d8d4afac4078461c24f98286959ca50'
    'flyhighfg.bin' = '7580818cad626fb862fbb16f883fd20f9fc1abaa36b866d182f2e70085738de6'
    'flyhighfg.json' = '7da90ce718cbb33a0046f9a9f08449d7a007a3c9fd20caf6dea1f13bf6d2b078'
    'graph.json' = '5d367b59abf2a086c8529b3c8b7ba3990e11189a4b2150b362c4597c75d87d12'
    'flyhighfg2/flyhighfg.bin' = 'c17d9baecfeec664607677cea5f69ff2d6400d68d8af4bb8fa0137853dc14e67'
    'flyhighfg2/flyhighfg.json' = 'aea723f2587ee531f4bc643fea47b7b96ea0815d8739ed74da6b1c612efb0ea6'
    'flyhighfg2/graph.json' = '21773ee4dd02f81d8d1edae806e7032462ef53f4a842b95170ffcbb1ed7eca71'
    'flyhighfg2s/flyhighfg.bin' = 'a1dce13a0baefa372647a6516cf0af334788127f6053d99908687129051de549'
    'flyhighfg2s/flyhighfg.json' = '643f25332e433a6c9a47eeca7fb04c9880c2c755a7a787fdaa89fc4443c0537e'
    'flyhighfg2s/graph.json' = '3e6e878b427d76c5632d9cf22013254c1091721ca2d3f484780514b900f80ff6'
 }
foreach($file in $expected.Keys){
    $path = Join-Path $Root $file
    if ($file.EndsWith('.json')){
        $bytes=[Text.Encoding]::UTF8.GetBytes([IO.File]::ReadAllText($path).Replace("`r`n","`n"))
        $stream=[IO.MemoryStream]::new($bytes)
        try { $hash=(Get-FileHash -InputStream $stream).Hash } finally { $stream.Dispose() }
    }else{ $hash=(Get-FileHash -LiteralPath $path).Hash }
    if($hash -ne $expected[$file]){ throw "Model checksum mismatch for $file" }
}
