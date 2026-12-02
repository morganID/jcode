use super::*;

pub async fn run_model_command(
    choice: &super::super::provider_init::ProviderChoice,
    model: Option<&str>,
    emit_json: bool,
    verbose: bool,
) -> Result<()> {
    let provider = super::super::provider_init::init_provider_quiet(choice, model).await?;

    if let Err(err) = provider.prefetch_models().await
        && !super::super::output::quiet_enabled()
    {
        eprintln!("Warning: failed to refresh dynamic model list: {}", err);
    }

    let routes = provider.model_routes();
    let filtered_routes = filter_cli_model_routes_for_choice(choice, &routes);
    let models = if filtered_routes.len() == routes.len() {
        collect_cli_model_names(&routes, provider.available_models_display())
    } else {
        collect_cli_model_names(&filtered_routes, Vec::new())
    };

    if models.is_empty() {
        anyhow::bail!(
            "No models found for provider '{}'. Check credentials or try a different --provider.",
            provider.name()
        );
    }

    if emit_json {
        let provider_label = super::super::provider_init::login_provider_for_choice(choice)
            .map(|provider| provider.display_name.to_string())
            .unwrap_or_else(|| {
                crate::provider_catalog::runtime_provider_display_name(provider.name())
            });
        let report = ModelListReport {
            provider: provider_label,
            selected_model: provider.model(),
            models,
            routes: filtered_routes
                .iter()
                .map(|route| ModelListRouteReport {
                    provider: cli_route_provider_display(&route.provider, &route.api_method),
                    model: route.model.clone(),
                    method: cli_api_method_display(&route.api_method),
                    available: route.available,
                })
                .collect(),
        };
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        if verbose {
            println!(
                "Provider: {}",
                crate::provider_catalog::runtime_provider_display_name(provider.name())
            );
            println!("Selected model: {}", provider.model());
            println!("Available models: {}", models.len());
            println!();
        }
        // Classify by the route's display provider (the same label exposed in
        // `--json`). A model served by several providers appears under each;
        // models with no route fall into an "Unclassified" group.
        use std::collections::{BTreeMap, BTreeSet};

        let mut by_provider: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut routed: BTreeSet<String> = BTreeSet::new();
        for route in filtered_routes.iter().filter(|route| route.available) {
            let label = cli_route_provider_display(&route.provider, &route.api_method);
            if !crate::provider::is_listable_model_name(route.model.trim()) {
                continue;
            }
            routed.insert(route.model.trim().to_string());
            let names = by_provider.entry(label).or_default();
            if !names.iter().any(|name| name == &route.model) {
                names.push(route.model.trim().to_string());
            }
        }
        let unclassified: Vec<String> = models
            .iter()
            .filter(|model| !routed.contains(model.as_str()))
            .cloned()
            .collect();
        if !unclassified.is_empty() {
            by_provider.insert("Unclassified".to_string(), unclassified);
        }

        for (provider, mut names) in by_provider {
            names.sort();
            println!("=== {} ({}) ===", provider, names.len());
            // Two aligned columns, sorted alphabetically.
            let name_width = names
                .iter()
                .map(|name| name.chars().count())
                .max()
                .unwrap_or(0)
                .min(52)
                .saturating_add(2);
            for pair in names.chunks(2) {
                if let Some(first) = pair.first() {
                    print!("{:<width$}", first, width = name_width);
                }
                if let Some(second) = pair.get(1) {
                    println!("{}", second);
                } else {
                    println!();
                }
            }
            println!();
        }
    }

    Ok(())
}
