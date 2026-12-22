# Comparing two snapshots. A snapshot part is a hashtable: name -> value.

function Compare-Maps($Before, $After) {
    $names = @($Before.Keys) + @($After.Keys) | Sort-Object -Unique
    foreach ($name in $names) {
        $old = if ($Before.ContainsKey($name)) { "$($Before[$name])" } else { '(absent)' }
        $new = if ($After.ContainsKey($name)) { "$($After[$name])" } else { '(absent)' }
        if ($old -cne $new) {
            New-Object PSObject -Property @{ Name = $name; Old = $old; New = $new }
        }
    }
}

function Format-Changes($Section, $Before, $After, $Noisy) {
    foreach ($change in Compare-Maps $Before $After) {
        # "noisy" = it also changed while you were doing nothing.
        $note = if ($Noisy.ContainsKey($change.Name)) { '   (noisy)' } else { '' }
        "  [$Section] $($change.Name): $($change.Old) -> $($change.New)$note"
    }
}
