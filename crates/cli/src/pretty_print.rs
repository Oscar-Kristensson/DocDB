pub fn heading1(title: &str) {
    let width = 40;
    let title_len = title.chars().count();
    
    // Fallback if the title is wider than the box
    if title_len > width {
        println!("{}", title);
        return;
    }
    
    let border = "/".repeat(width);
    
    println!("\n\n{}", border);
    // Uses Rust's built-in string alignment format: 
    // {:^width$} centers the text within the specified width
    println!("{:^width$}", title, width = width);
    println!("{}\n\n", border);
}





pub fn heading2(title: &str) {
    let width = 40;
    let title_len = title.chars().count();
    
    // Ensure the title isn't too long for the specified width
    if title_len + 8 > width {
        println!("/// {} ///", title);
        return;
    }
    
    // Calculate padding (6 accounts for the "/// " and " ///" formatting)
    let total_pad = width - title_len - 6;
    let left_pad = total_pad / 2;
    let right_pad = total_pad - left_pad;
    
    let left_side = "/".repeat(left_pad + 3);
    let right_side = "/".repeat(right_pad + 3);

    println!("\n{} {} {}", left_side, title, right_side);
}