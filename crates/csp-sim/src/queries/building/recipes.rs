//! What a recipe uses up and makes (`queries::building`).

use super::*;

/// The good a recipe makes (`recipeGood`): its first output.
pub fn recipe_good(recipe: &Recipe) -> &'static str {
    recipe.output.0[0].0
}

/// The goods a recipe's batch uses up, in its order.
pub fn recipe_input(recipe: &Recipe) -> Vec<(Good, f64)> {
    recipe.input.0.iter().filter_map(|(g, n)| good_of(g).map(|g| (g, *n))).collect()
}

/// The goods a recipe's batch makes, in its order.
pub fn recipe_output(recipe: &Recipe) -> Vec<(Good, f64)> {
    recipe.output.0.iter().filter_map(|(g, n)| good_of(g).map(|g| (g, *n))).collect()
}
