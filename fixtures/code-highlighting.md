# Code examples

```rust
fn main() {
    println!("Hello, Quartz!");
}
```

```cpp
#include <iostream>
#include <vector>
#include <algorithm>
#include <string>

struct User {
    int id;
    std::string name;
    bool active;
};

class UserRepository {
public:
    explicit UserRepository(std::vector<User> users)
        : users_(std::move(users)) {}

    auto activeUsers() const {
        std::vector<User> result;
        std::copy_if(users_.begin(), users_.end(),
            std::back_inserter(result),
            [](const User& user) { return user.active; });
        return result;
    }

private:
    std::vector<User> users_;
};

int main() {
    UserRepository repository({{1, "Alice", true}});
    for (const auto& user : repository.activeUsers()) {
        std::cout << user.name << std::endl;
    }
}
```

```css
.container {
  width: min(100% - 2rem, 1200px);
}
```
