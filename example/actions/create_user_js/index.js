function main(username) {
    const uuid = Ordinary.insertUser({
        username,
        comments: [],
        conversations: [],
        messages: [],
    });

    Ordinary.setTokenClaims(
        username,
        { user: uuid, role: 1 },
    );
}
